use std::{fs, io};

pub fn enabled() -> io::Result<bool> {
    crate::codex::home()
        .join("switcher-show-fast-models")
        .try_exists()
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let home = crate::codex::home();
    let flag = home.join("switcher-show-fast-models");
    if enabled {
        fs::create_dir_all(home)?;
        return fs::write(flag, []);
    }
    match fs::remove_file(flag) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn base_model(id: &str) -> Option<&str> {
    let base = id.get(..id.len().checked_sub(5)?)?;
    (!base.is_empty() && id[base.len()..].eq_ignore_ascii_case("-fast")).then_some(base)
}

pub fn is_alias(id: &str) -> bool {
    base_model(id).is_some()
}

pub fn pair_aliases(ids: &mut Vec<&str>) {
    let positions: std::collections::HashMap<_, _> = ids
        .iter()
        .copied()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    ids.sort_by_cached_key(|id| {
        let original = positions[id];
        match base_model(id).and_then(|base| positions.get(base)) {
            Some(&base) => (base, true),
            None => (original, false),
        }
    });
}
