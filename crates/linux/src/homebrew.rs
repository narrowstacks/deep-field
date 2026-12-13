//! Copies that Homebrew installed (the deep-field cask in narrowstacks/homebrew-deep-field). Their
//! files sit in a folder named for the version, `<prefix>/Caskroom/deep-field/<version>/...`,
//! which the next `brew upgrade` deletes. So a path kept past this run, such as the autostart
//! entry's, names the link Homebrew keeps in `<prefix>/bin` instead, and a newer version is got
//! with `brew upgrade` rather than from the release page.

use std::path::{Path, PathBuf};

/// Homebrew's prefix, when `exe` is inside its Caskroom (or Cellar, for a formula).
fn prefix_of(exe: &Path) -> Option<&Path> {
    exe.ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "Caskroom" || n == "Cellar"))
        .and_then(Path::parent)
}

/// Whether this program runs from a Homebrew install.
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| prefix_of(&exe).is_some())
}

/// A path to the program `exe` that lasts across upgrades: Homebrew's link to it in
/// `<prefix>/bin` when `exe` is a Homebrew copy and that link leads to this same file, else `exe`.
pub fn lasting_path(exe: &Path) -> PathBuf {
    let link = prefix_of(exe).zip(exe.file_name()).map(|(prefix, name)| prefix.join("bin").join(name));
    match link {
        Some(link) if link.canonicalize().is_ok_and(|to| exe.canonicalize().is_ok_and(|me| me == to)) => link,
        _ => exe.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prefix_is_the_folder_above_the_caskroom_or_cellar() {
        let cask = Path::new("/home/linuxbrew/.linuxbrew/Caskroom/deep-field/0.5.0/DeepField-0.5.0-Linux-x86_64/deepfield");
        assert_eq!(prefix_of(cask), Some(Path::new("/home/linuxbrew/.linuxbrew")));
        let formula = Path::new("/opt/brew/Cellar/deep-field/0.5.0/libexec/deepfield");
        assert_eq!(prefix_of(formula), Some(Path::new("/opt/brew")));
        assert_eq!(prefix_of(Path::new("/home/a/DeepField-0.5.0-Linux-x86_64/deepfield")), None);
    }

    #[test]
    fn a_homebrew_copy_is_named_by_its_link_in_bin() {
        let root = std::env::temp_dir().join(format!("deepfield-homebrew-{}", std::process::id()));
        let dir = root.join("Caskroom/deep-field/0.5.0/DeepField-0.5.0-Linux-x86_64");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        let exe = dir.join("deepfield-wallpaper");
        std::fs::write(&exe, "").unwrap();
        // no link yet: the copy's own path
        assert_eq!(lasting_path(&exe), exe);
        std::os::unix::fs::symlink(&exe, root.join("bin/deepfield-wallpaper")).unwrap();
        assert_eq!(lasting_path(&exe), root.join("bin/deepfield-wallpaper"));
        // a link to another copy is not this program
        let other = dir.join("deepfield");
        std::fs::write(&other, "").unwrap();
        std::os::unix::fs::symlink(&exe, root.join("bin/deepfield")).unwrap();
        assert_eq!(lasting_path(&other), other);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
