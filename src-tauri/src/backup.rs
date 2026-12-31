//! Дані та бекапи IPTV2.
//!
//! Логіка визначення папки даних (за пріоритетом):
//! 1. $IPTV2_DATA_DIR — явно задана папка (найвищий пріоритет).
//! 2. Портативний режим: папка "IPTV2-data" поруч з .AppImage файлом.
//!    Визначається через $APPIMAGE (встановлює AppImage runtime).
//!    Використовується canonicalize(), щоб symlink вів до реального файлу.
//! 3. Fallback: ~/.local/share/IPTV2/ (якщо поруч з AppImage немає прав на запис).
//!
//! ВАЖЛИВО: ми НІКОЛИ не пишемо всередині $APPIMAGE (це read-only файл)
//! і НІКОЛИ не пишемо в /tmp/.mount_* (тимчасове монтування).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Повертає базову папку для даних IPTV2.
/// Гарантує, що папка існує і доступна для запису.
pub fn data_dir() -> PathBuf {
    // 1. Явно задана папка через env
    if let Ok(custom) = std::env::var("IPTV2_DATA_DIR") {
        let p = PathBuf::from(custom);
        match ensure_writable(&p) {
            Ok(()) => return p,
            Err(e) => eprintln!("⚠️  IPTV2_DATA_DIR={}: {}", p.display(), e),
        }
    }

    // 2. Портативний режим: <dirname(realpath(AppImage))>/IPTV2-data/
    if let Some(dir) = portable_data_dir() {
        return dir;
    }

    // 3. Fallback: XDG
    let base = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("IPTV2");
    let _ = ensure_writable(&base);
    eprintln!("ℹ️  Fallback: дані в {}", base.display());
    base
}

/// Портативна папка: <dirname(realpath(AppImage))>/IPTV2-data/
///
/// Ключові моменти:
/// - $APPIMAGE встановлюється AppImage runtime (повний шлях до .AppImage).
/// - canonicalize() розкриває symlink → реальний шлях до файлу.
/// - Якщо папка вже існує — використовуємо її.
/// - Якщо не вдалося створити/записати — повертаємо None (→ XDG fallback).
fn portable_data_dir() -> Option<PathBuf> {
    let appimage_env = std::env::var("APPIMAGE").ok()?;
    let raw_path = PathBuf::from(&appimage_env);

    // Розкриваємо symlink, щоб отримати реальний шлях до файлу
    let real_path = raw_path.canonicalize().unwrap_or(raw_path.clone());

    // Перевіряємо, що це файл (а не директорія)
    if !real_path.is_file() {
        eprintln!("⚠️  APPIMAGE={} не є файлом", real_path.display());
        return None;
    }

    let parent = real_path.parent()?;
    let data = parent.join("IPTV2-data");

    // Якщо папка вже існує — використовуємо (навіть якщо порожня)
    if data.is_dir() {
        println!("📁 Портативна папка даних (існуюча): {}", data.display());
        return Some(data);
    }

    // Інакше — створюємо
    match ensure_writable(&data) {
        Ok(()) => {
            println!("📁 Портативна папка даних (створена): {}", data.display());
            Some(data)
        }
        Err(e) => {
            eprintln!("⚠️  Не вдалося створити {}: {}", data.display(), e);
            None
        }
    }
}

/// Перевіряє, що папка існує, це директорія, і в неї можна писати.
fn ensure_writable(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if !dir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!("{} не є директорією", dir.display()),
        ));
    }
    // Тестовий запис
    let test = dir.join(".write_test");
    std::fs::write(&test, b"ok")?;
    let _ = std::fs::remove_file(&test);
    Ok(())
}

pub fn backup_dir() -> PathBuf {
    let base = data_dir().join("backups");
    let _ = std::fs::create_dir_all(&base);
    base
}

pub fn state_file() -> PathBuf {
    data_dir().join("state.json")
}

/// Зробити бекап JSON-рядка. Повертає шлях до файлу.
pub fn make_backup(settings_json: &str) -> std::io::Result<PathBuf> {
    let dir = backup_dir();
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("backup-{}.json", ts));
    std::fs::write(&path, settings_json)?;

    // Прибрати старі (залишити 5 останніх)
    let mut entries: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("backup-"))
        .collect();
    entries.sort_by_key(|e| {
        e.metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    while entries.len() > 5 {
        let old = entries.remove(0);
        let _ = std::fs::remove_file(old.path());
    }

    Ok(path)
}

/// Прочитати найсвіжіший бекап (якщо є).
pub fn latest_backup() -> Option<String> {
    let mut entries: Vec<_> = std::fs::read_dir(backup_dir()).ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("backup-"))
        .collect();
    entries.sort_by_key(|e| {
        e.metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    let last = entries.last()?;
    std::fs::read_to_string(last.path()).ok()
}
