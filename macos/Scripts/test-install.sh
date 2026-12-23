#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
app=${1:-"$scripts/../../dist/JuLing.app"}
work=$(mktemp -d /tmp/juling-install-test.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
export JULING_INSTALL_DIR="$work/Input Methods"
export JULING_APPLICATIONS_DIR="$work/Applications"
export JULING_SKIP_REGISTER=1
target="$JULING_INSTALL_DIR/JuLing.app"
bash "$scripts/install.sh" --app "$app"
codesign --verify --deep --strict "$target"
if [[ -d "$(dirname "$app")/句翎注音.app" ]]; then
    codesign --verify --deep --strict "$JULING_APPLICATIONS_DIR/句翎注音.app"
fi
settings="Contents/Helpers/JuLingSettings.app/Contents/MacOS/JuLingSettings"
test -x "$target/$settings"
swiftc - -o "$work/settings" <<'SWIFT'
import AppKit
NSApplication.shared.setActivationPolicy(.accessory)
DispatchQueue.main.asyncAfter(deadline: .now() + 15) { exit(0) }
NSApplication.shared.run()
SWIFT
swiftc - -o "$work/blocks-launch" <<'SWIFT'
import Foundation
typealias Copy = @convention(c) (Int32, CFString) -> Unmanaged<CFArray>?
let services = dlopen("/System/Library/Frameworks/CoreServices.framework/CoreServices", RTLD_NOW)
guard let symbol = dlsym(services, "_LSCopyApplicationsWithPath") else { exit(2) }
let running = unsafeBitCast(symbol, to: Copy.self)(-2, CommandLine.arguments[1] as CFString)?.takeRetainedValue()
exit((running as [AnyObject]? ?? []).isEmpty ? 1 : 0)
SWIFT
resolved=$(cd "$target" && pwd -P)
cp "$work/settings" "$target/Contents/MacOS/Blocker"
"$target/Contents/MacOS/Blocker" & blocker=$!
sleep 1
"$work/blocks-launch" "$resolved" || { echo '無法重現系統的輸入法存活判斷。' >&2; exit 1; }
kill "$blocker"
wait "$blocker" 2>/dev/null || true
rm "$target/Contents/MacOS/Blocker"
cp "$work/settings" "$target/$settings"
"$target/Contents/MacOS/JuLing" --settings & settings_pid=$!
sleep 1
[[ "$(ps -p "$settings_pid" -o command=)" == *"/$settings --settings" ]] || { echo '設定沒有換成獨立程式。' >&2; exit 1; }
blocked=0
"$work/blocks-launch" "$resolved" || blocked=$?
[[ $blocked == 1 ]] || { echo '設定視窗會讓系統不重新啟動輸入法。' >&2; exit 1; }
bash "$scripts/install.sh" --app "$app"
if kill -0 "$settings_pid" 2>/dev/null; then
    echo '更新後舊設定視窗未結束。' >&2
    exit 1
fi
printf 'import Foundation\nThread.sleep(forTimeInterval: 15)\n' | swiftc - -o "$work/JuLing"
cp "$work/JuLing" "$target/Contents/MacOS/JuLing"
"$target/Contents/MacOS/JuLing" & old=$!
leaked_dir="$JULING_INSTALL_DIR/.juling-install.LEAKED/JuLing.app/Contents/MacOS"
mkdir -p "$leaked_dir"
cp "$work/JuLing" "$leaked_dir/JuLing"
"$leaked_dir/JuLing" & leaked=$!
"$work/JuLing" & other=$!
sleep 0.3
kill -0 "$old" "$leaked" "$other"
bash "$scripts/install.sh" --app "$app"
if kill -0 "$old" 2>/dev/null; then
    echo '舊版句翎未結束。' >&2
    exit 1
fi
if kill -0 "$leaked" 2>/dev/null; then
    echo '被替換暫存路徑殘留的舊版句翎未結束。' >&2
    exit 1
fi
rm -rf "$JULING_INSTALL_DIR/.juling-install.LEAKED"
kill -0 "$other"
kill "$other"
codesign --verify --deep --strict "$target"
stage="$JULING_INSTALL_DIR/.juling-update-$(uuidgen)/JuLing.app"
mkdir -p "$(dirname "$stage")"
ditto "$app" "$stage"
helper="$stage/Contents/MacOS/JuLingInstall"
/usr/bin/xattr -drs com.apple.quarantine "$stage"
codesign --verify --deep --strict "$stage"
if "$helper" install "$target" --keep-pid 1 || "$helper" install "$target" --keep-pid "$other"; then
    echo '不合法的保留行程參數未被拒絕。' >&2
    exit 1
fi
swiftc - -o "$work/parent" <<'SWIFT'
import Foundation
let child = Process()
child.executableURL = URL(fileURLWithPath: CommandLine.arguments[1])
child.arguments = ["install", CommandLine.arguments[2], "--keep-pid", String(getpid())]
try child.run()
child.waitUntilExit()
exit(child.terminationStatus)
SWIFT
cp "$work/parent" "$target/Contents/MacOS/JuLing"
sibling="$JULING_INSTALL_DIR/.juling-launcher-$(uuidgen)/JuLing.app/Contents/MacOS"
mkdir -p "$sibling"
cp "$work/JuLing" "$sibling/JuLing"
"$sibling/JuLing" & sibling_pid=$!
sleep 0.3
kill -0 "$sibling_pid"
"$target/Contents/MacOS/JuLing" "$helper" "$target"
if kill -0 "$sibling_pid" 2>/dev/null; then
    echo '保留呼叫者時未結束其他句翎行程。' >&2
    exit 1
fi
if [[ -e "$stage/Contents/MacOS/JuLing" ]]; then
    echo '換下來的舊版仍可被系統重新啟動，會和新版同時執行。' >&2
    exit 1
fi
codesign --verify --deep --strict "$target"
echo '已驗證 --keep-pid 僅保留呼叫者，換下來的舊版無法再啟動。'
bash "$scripts/uninstall.sh"
test ! -e "$target"
python3 - "$scripts/.." <<'PY'
import plistlib, sys
from pathlib import Path

macos = Path(sys.argv[1]).resolve()
info = plistlib.loads((macos / "Resources/Info.plist").read_bytes())
assert not info.get("LSBackgroundOnly"), "Info.plist 禁止使用 LSBackgroundOnly，請改用 LSUIElement"
assert info.get("LSUIElement") is True, "Info.plist 必須設定 LSUIElement=true"
assert info.get("TICapsLockLanguageSwitchCapable") is True, "Info.plist 必須設定 TICapsLockLanguageSwitchCapable=true，否則無法用 Caps Lock 切換輸入法"
assert info.get("TISInputSourceID"), "Info.plist 頂層必須設定 TISInputSourceID"
modes = info.get("ComponentInputModeDict", {}).get("tsInputModeListKey", {})
assert modes, "Info.plist 缺少 tsInputModeListKey"
for mode_id, mode in modes.items():
    assert mode.get("tsInputModeDefaultStateKey") is True, f"{mode_id} 缺少 tsInputModeDefaultStateKey=true"
    assert "TISInputSourceID" not in mode, f"{mode_id} 子字典禁止重複宣告 TISInputSourceID"

for swift_file in (macos / "Scripts").glob("*.swift"):
    text = swift_file.read_text(encoding="utf-8")
    if any(tok in text for tok in ("TISRegisterInputSource", "TISEnableInputSource", "TISCreateInputSourceList")):
        assert "NSApplication.shared" in text, f"{swift_file.name} 呼叫 Carbon TIS API 前必須初始化 NSApplication.shared"
replace_src = (macos / "Scripts/replace.swift").read_text(encoding="utf-8")
launcher = (macos / "Scripts/launcher.swift").read_text(encoding="utf-8")
settings_info = plistlib.loads((macos / "Resources/SettingsInfo.plist").read_bytes())
assert settings_info["CFBundleIdentifier"] != info["CFBundleIdentifier"], "設定程式不可與輸入法共用識別碼，否則更新後系統不會重新啟動輸入法"
ime_main = (macos / "Sources/JuLingIME/main.swift").read_text(encoding="utf-8")
assert "execv(" in ime_main and ime_main.index("execv(") < ime_main.index("NSApplication.shared"), "輸入法必須在建立 NSApplication 前把設定交給獨立程式，否則更新後開著的 App 會打不出字"
assert "if exists { startInputMethod() }" in replace_src and '"-n", "-g"' in replace_src, "replace.swift 更新後必須主動開新的輸入法行程，否則開著的 App 會打不出字"
for token in ("--keep-pid", "getppid()", 'action == "install"', "pid != keepPid"):
    assert token in replace_src, f"replace.swift 缺少 {token}"
for token in (".juling-install.lock", "LOCK_EX | LOCK_NB", "O_NOFOLLOW", "SecTranslocateCreateOriginalPathForURL",
              "com.apple.quarantine", "RENAME_SWAP", "RENAME_EXCL", "TISSelectInputSource", "--settings"):
    assert token in launcher, f"launcher.swift 缺少 {token}"
assert "句翎注音已安裝並啟用" not in launcher
assert "com.apple.IntlDataCache" in replace_src, "replace.swift 安裝時必須刷新使用者 IntlDataCache 避免系統設定不顯示新輸入法"
assert "contentsOfDirectory(\n            at: cacheRoot" in replace_src, "replace.swift 必須清除所有沙盒 App 子目錄的 IntlDataCache，否則文字編輯等 App 看不到新輸入法"
assert "com.apple.systempreferences" in replace_src, "replace.swift 必須確認系統設定未開啟才重啟 KeyboardSettings，避免跳出擴充套件錯誤"
assert "TextInputSwitcher" in replace_src, "replace.swift 安裝時必須重啟 TextInputSwitcher 讓 Caps Lock 切換設定生效"
assert "TISDisableInputSource" not in replace_src, "replace.swift 不可停用父容器 Keyboard Input Method，否則沙盒 App 會隱藏此輸入法"
assert "runningApplications(withBundleIdentifier:" in replace_src, "replace.swift 必須透過 NSRunningApplication 補抓已 unlink 的舊版 IMK 行程"
launcher_src = (macos / "Scripts/launcher.swift").read_text(encoding="utf-8")
assert "needsBundleReplace(" in launcher_src, "launcher.swift 複製自身至應用程式前必須比對版本，禁止將較新版本降版"
macos_wf = (macos.parent / ".github/workflows/macos.yml").read_text(encoding="utf-8")
assert ("lipo " + "-verify_arch") not in macos_wf, "macos.yml 的 lipo 必須把輸入檔放在 -verify_arch 前面"
package_src = (macos / "Scripts/package-dmg.sh").read_text(encoding="utf-8")
assert "ln -s /Applications" not in package_src, "DMG 雙擊即可安裝，禁止放 Applications 捷徑讓使用者誤以為要拖曳"
print("macOS IMK 靜態結構檢查通過")
PY
echo '已驗證安裝、精確停止舊行程、保留同名程式、原地更新及卸載。'
