#![windows_subsystem = "windows"]

fn main() {
    use windows::Win32::Foundation::{GetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    juling_tip::serve_with_startup("1.0.99", || {
        let handles: Vec<_> = std::env::args().skip(3).collect();
        assert_eq!(handles.len(), 4);
        for value in handles {
            let handle = HANDLE(value.parse::<usize>().unwrap() as _);
            let mut flags = 0;
            unsafe { GetHandleInformation(handle, &mut flags).unwrap() };
            assert_eq!(flags & HANDLE_FLAG_INHERIT.0, 0);
        }
    })
    .unwrap();
}
