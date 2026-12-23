//! Files that hold what people would miss: their statistics and settings. Two promises: a crash
//! at any moment leaves the old file or the new one, and nothing that could not be read is ever
//! written over without a copy. Free of Godot types.

use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Such a file, and whether we may write to it.
#[derive(Clone, Debug)]
pub struct Kept {
    path: String,
    /// There is something in it that we do not know and have no copy of, so it stays as it is.
    closed: bool,
}

impl Kept {
    pub fn at(path: impl Into<String>) -> Self {
        Self { path: path.into(), closed: false }
    }
    #[cfg(test)]
    pub fn path(&self) -> &str {
        &self.path
    }
    /// Without the folder, for telling people.
    pub fn name(&self) -> String {
        short(Path::new(&self.path))
    }
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// What is in it; `None` if there is no file yet. One that is there but cannot be read is not
    /// written to from then on, even if it turns out to be readable later: whatever we have by
    /// then was made up without it.
    pub fn read(&mut self) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => {
                self.closed = true;
                Err(e)
            }
        }
    }

    /// Makes a copy with a name that is still free, and returns that, unless there is no file.
    /// With a copy one may write to the file; if there cannot be one, not any more.
    pub fn set_aside(&mut self, what: &str) -> io::Result<Option<String>> {
        let copy = self.copy(what);
        self.closed = copy.is_err();
        copy
    }
    fn copy(&self, what: &str) -> io::Result<Option<String>> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut names = (1..1000).map(|n| PathBuf::from(format!("{}.{what}{n}", self.path)));
        let free = names.find(|p| !p.exists());
        let copy = free.ok_or_else(|| io::Error::other("there are too many copies"))?;
        replace(&copy.to_string_lossy(), &bytes)?;
        Ok(Some(short(&copy)))
    }

    /// All or nothing.
    pub fn write(&self, text: &str) -> io::Result<()> {
        if self.closed {
            let why = "it could not be read, and there is no copy of it";
            return Err(io::Error::new(ErrorKind::PermissionDenied, why));
        }
        replace(&self.path, text.as_bytes())
    }
}

fn short(path: &Path) -> String {
    path.file_name().map_or("?".into(), |n| n.to_string_lossy().into_owned())
}

/// Puts a complete file in the place of the old one.
fn replace(path: &str, bytes: &[u8]) -> io::Result<()> {
    let new = format!("{path}.new");
    let written = std::fs::File::create(&new).and_then(|mut file| {
        file.write_all(bytes)?;
        // The new name may otherwise reach the disk before what is in the file.
        file.sync_all()
    });
    let done = written.and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder for one test, empty.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tumblefire-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        pub fn file(&self, name: &str) -> String {
            self.0.join(name).to_str().unwrap().into()
        }
        pub fn names(&self) -> Vec<String> {
            let mut all: Vec<_> =
                std::fs::read_dir(&self.0).unwrap().map(|f| short(&f.unwrap().path())).collect();
            all.sort();
            all
        }
        /// There, but not readable, whoever runs the tests: a folder in place of the file.
        pub fn block(&self, name: &str) -> String {
            std::fs::create_dir(self.0.join(name)).unwrap();
            self.file(name)
        }
        /// Whatever was the matter is over, and there is the file.
        pub fn unblock(&self, name: &str, text: &str) {
            std::fs::remove_dir(self.0.join(name)).unwrap();
            std::fs::write(self.0.join(name), text).unwrap();
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_could_not_be_read_stays() {
        let dir = Folder::new("kept");
        let mut file = Kept::at(dir.block("a.cfg"));
        assert!(file.read().is_err() && file.closed());
        dir.unblock("a.cfg", "precious");
        assert!(file.write("nothing").is_err());
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), "precious");
        // With a copy it may go.
        assert_eq!(file.set_aside("old").unwrap().as_deref(), Some("a.cfg.old1"));
        file.write("new").unwrap();
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.file("a.cfg.old1")).unwrap(), "precious");
        assert_eq!(dir.names(), ["a.cfg", "a.cfg.old1"]);
        // Without one it may not, however well it could be read before.
        let mut file = Kept::at(dir.file("b.cfg"));
        assert_eq!(file.read().unwrap(), None);
        assert_eq!(file.set_aside("old").unwrap(), None);
        file.write("fine").unwrap();
        dir.block("b.cfg.old1.new");
        assert!(file.set_aside("old").is_err() && file.write("nothing").is_err());
        assert_eq!(file.read().unwrap().unwrap(), b"fine");
    }

    #[test]
    fn half_a_file_is_never_in_its_place() {
        let dir = Folder::new("half");
        let mut file = Kept::at(dir.file("a.cfg"));
        file.write("old").unwrap();
        // The process ended while writing the next one.
        std::fs::write(dir.file("a.cfg.new"), "ne").unwrap();
        assert_eq!(file.read().unwrap().unwrap(), b"old");
        file.write("newer").unwrap();
        assert_eq!(file.read().unwrap().unwrap(), b"newer");
        assert_eq!(dir.names(), ["a.cfg"]);
        // It cannot be written at all.
        dir.block("a.cfg.new");
        assert!(file.write("newest").is_err());
        assert_eq!(file.read().unwrap().unwrap(), b"newer");
    }
}
