use super::home;
use std::ptr;

pub(super) fn active_chats(start: u64) -> Option<i32> {
    count_since(&home().join("sqlite/codex.db"), start)
}

fn count_since(path: &std::path::Path, start: u64) -> Option<i32> {
    let file = std::ffi::CString::new(path.to_str()?).ok()?;
    let sql = std::ffi::CString::new(format!(
        "SELECT COUNT(*) FROM active_chat_turns WHERE observed_at_ms >= {start}"
    ))
    .ok()?;
    let mut db = ptr::null_mut();
    let mut result = None;
    unsafe {
        if sqlite3_open_v2(file.as_ptr(), &mut db, 1, ptr::null()) == 0 {
            sqlite3_busy_timeout(db, 250);
            let code = sqlite3_exec(
                db,
                sql.as_ptr(),
                Some(count_row),
                (&mut result as *mut Option<i32>).cast(),
                ptr::null_mut(),
            );
            if code != 0 {
                result = None;
            }
        }
        if !db.is_null() {
            sqlite3_close(db);
        }
    }
    result
}
type Db = *mut std::ffi::c_void;
type C = std::ffi::c_char;
unsafe extern "C" fn count_row(data: Db, count: i32, cols: *mut *mut C, _: *mut *mut C) -> i32 {
    unsafe {
        if count == 1 && !(*cols).is_null() {
            *data.cast::<Option<i32>>() = std::ffi::CStr::from_ptr(*cols)
                .to_str()
                .ok()
                .and_then(|n| n.parse().ok());
        }
    }
    0
}
#[link(name = "winsqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(path: *const C, db: *mut Db, flags: i32, vfs: *const C) -> i32;
    fn sqlite3_busy_timeout(db: Db, ms: i32) -> i32;
    fn sqlite3_exec(
        db: Db,
        sql: *const C,
        cb: Option<unsafe extern "C" fn(Db, i32, *mut *mut C, *mut *mut C) -> i32>,
        data: Db,
        error: *mut *mut C,
    ) -> i32;
    fn sqlite3_close(db: Db) -> i32;
}

#[cfg(test)]
mod tests {
    use super::{count_since, sqlite3_close, sqlite3_exec, sqlite3_open_v2};
    use std::{ffi::CString, ptr};

    #[test]
    fn active_chat_query_fails_closed_and_ignores_older_turns() {
        let path =
            std::env::temp_dir().join(format!("codex-switcher-activity-{}.db", std::process::id()));
        assert_eq!(count_since(&path, 100), None);
        let file = CString::new(path.to_str().unwrap()).unwrap();
        let schema = c"CREATE TABLE active_chat_turns (observed_at_ms INTEGER);
                       INSERT INTO active_chat_turns VALUES(99), (100), (101);";
        let mut db = ptr::null_mut();
        unsafe {
            assert_eq!(sqlite3_open_v2(file.as_ptr(), &mut db, 6, ptr::null()), 0);
            assert_eq!(count_since(&path, 100), None);
            assert_eq!(
                sqlite3_exec(db, schema.as_ptr(), None, ptr::null_mut(), ptr::null_mut()),
                0
            );
            assert_eq!(sqlite3_close(db), 0);
        }
        let result = [count_since(&path, 100), count_since(&path, 102)];
        std::fs::remove_file(path).unwrap();
        assert_eq!(result, [Some(2), Some(0)]);
    }
}
