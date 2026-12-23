#ifndef JULING_FFI_H
#define JULING_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct JuLingEngine JuLingEngine;
typedef struct JuLingLibrary JuLingLibrary;
typedef struct JuLingImportPlan JuLingImportPlan;

typedef struct JuLingPreedit {
    char *text;
    size_t start;
    size_t end;
} JuLingPreedit;

typedef struct JuLingPrefs {
    bool simplified;
    bool full_width;
    bool auto_select;
    bool mixed_input;
    bool prediction;
    bool horizontal;
    bool memory_enabled;
} JuLingPrefs;

typedef struct JuLingPhraseEntry {
    char *code;
    char *title;
    char *text;
    char *category;
    bool starred;
} JuLingPhraseEntry;

/* 記憶體釋放 */
void juling_string_free(char *ptr);
void juling_preedit_free(JuLingPreedit *preedit);
void juling_phrase_entry_free(JuLingPhraseEntry *entry);

/* 版本與輔助 */
const char *juling_version(void);
bool juling_is_zhuyin_tone_pair(uint16_t previous_vk, uint16_t next_vk);

/* Engine 輸入法引擎 */
JuLingEngine *juling_engine_new(const char *dir_utf8);
void juling_engine_free(JuLingEngine *engine);
void juling_engine_start_memory_writer(JuLingEngine *engine);
void juling_engine_set_private(JuLingEngine *engine, bool is_private);

bool juling_engine_wants(const JuLingEngine *engine, uint16_t vk, bool shift, bool ctrl);
bool juling_engine_can_switch_language(const JuLingEngine *engine);
char *juling_engine_press(JuLingEngine *engine, uint16_t vk, bool shift, bool ctrl);
void juling_engine_clear(JuLingEngine *engine);
char *juling_engine_view(const JuLingEngine *engine);
char *juling_engine_popup_text(const JuLingEngine *engine, bool inline_mode);
bool juling_engine_preedit(const JuLingEngine *engine, JuLingPreedit *out);
void juling_engine_refresh_mode(JuLingEngine *engine);

bool juling_engine_simplified(const JuLingEngine *engine);
bool juling_engine_full_width(const JuLingEngine *engine);
bool juling_engine_auto_select(const JuLingEngine *engine);
bool juling_engine_mixed_input(const JuLingEngine *engine);
bool juling_engine_prediction(const JuLingEngine *engine);
bool juling_engine_horizontal(const JuLingEngine *engine);
bool juling_engine_memory_enabled(const JuLingEngine *engine);
bool juling_engine_english_segment(const JuLingEngine *engine);
char *juling_engine_width_label(const JuLingEngine *engine);

void juling_engine_toggle(JuLingEngine *engine);
void juling_engine_toggle_width(JuLingEngine *engine);
void juling_engine_toggle_auto_select(JuLingEngine *engine);
void juling_engine_toggle_mixed_input(JuLingEngine *engine);
void juling_engine_toggle_prediction(JuLingEngine *engine);
void juling_engine_toggle_horizontal(JuLingEngine *engine);
void juling_engine_toggle_memory(JuLingEngine *engine);
void juling_engine_clear_memory(JuLingEngine *engine);

/* Preferences 偏好讀寫 */
bool juling_prefs_read(const char *dir_utf8, JuLingPrefs *out, char **err_out);
bool juling_prefs_save_simplified(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_full_width(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_auto_select(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_mixed_input(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_prediction(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_horizontal(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_save_memory(const char *dir_utf8, bool value, char **err_out);
bool juling_prefs_clear_memory(const char *dir_utf8, char **err_out);

/* Phrase Library 話術庫 */
JuLingLibrary *juling_library_open(const char *dir_utf8, char **err_out);
void juling_library_free(JuLingLibrary *lib);
size_t juling_library_count(const JuLingLibrary *lib);
bool juling_library_entry_at(const JuLingLibrary *lib, size_t index, JuLingPhraseEntry *out);
char *juling_library_categories_json(const JuLingLibrary *lib);
char *juling_library_suggest_code(const JuLingLibrary *lib);
bool juling_library_save(
    JuLingLibrary *lib,
    int64_t index_or_neg1,
    const char *code_utf8,
    const char *title_utf8,
    const char *text_utf8,
    const char *category_utf8,
    bool starred,
    size_t *saved_index_out,
    char **err_out
);
bool juling_library_delete_many(
    JuLingLibrary *lib,
    const size_t *indices,
    size_t count,
    char **err_out
);
/* category_nullable: NULL 表示不變更，"" 表示移至未分類。starred_tri: -1 不變、0 取消、1 標星號。 */
bool juling_library_organize(
    JuLingLibrary *lib,
    const size_t *indices,
    size_t count,
    const char *category_nullable,
    int8_t starred_tri,
    char **err_out
);
/* count == 0 表示匯出全部有效話術。 */
bool juling_library_export(
    const JuLingLibrary *lib,
    const char *path_utf8,
    const size_t *indices,
    size_t count,
    size_t *exported_count_out,
    char **err_out
);
JuLingImportPlan *juling_library_preview_import(
    const JuLingLibrary *lib,
    const char *path_utf8,
    size_t *added_out,
    size_t *skipped_out,
    char **err_out
);
/* 無論成功或失敗皆會消耗並釋放 plan。 */
bool juling_library_apply_import(
    JuLingLibrary *lib,
    JuLingImportPlan *plan,
    char **err_out
);
void juling_import_plan_free(JuLingImportPlan *plan);

#ifdef __cplusplus
}
#endif

#endif /* JULING_FFI_H */
