//! The folder of the pictures: `<id / 1000>/<id>.png` or `.jpg`, and
//! `<id>-thumb` beside it. The table `game_images` says which there are.

use super::error::{Error, Result};
use super::picture::{Encoded, Picture};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ImageStore {
    dir: PathBuf,
}

fn failed(what: &str, path: &Path, e: std::io::Error) -> Error {
    Error::Internal(format!("{what} {}: {e}", path.display()))
}

/// Run file work off the async threads.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await.map_err(|e| Error::Internal(e.to_string()))?
}

/// Whole or not at all: a reader never finds half a picture.
fn write(path: &Path, data: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    let written = std::fs::File::create(&part)
        .and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&part, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        failed("writing", path, e)
    })
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed("deleting", path, e)),
        _ => Ok(()),
    }
}

impl ImageStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Make the folder, and see that it can be written to: better when the
    /// server starts than at the first upload.
    pub fn prepare(&self) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| failed("making the image folder", &self.dir, e))?;
        let probe = self.dir.join(".probe");
        write(&probe, b"")?;
        remove(&probe)
    }

    /// Only from the id and one of the types that `picture` writes, so
    /// nothing a client sends is ever part of a path.
    fn path(&self, id: i32, mime: &str, thumb: bool) -> Result<PathBuf> {
        let ext = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            other => return Err(Error::Internal(format!("picture {id} has the type {other}"))),
        };
        let suffix = if thumb { "-thumb" } else { "" };
        Ok(self.dir.join((id / 1000).to_string()).join(format!("{id}{suffix}.{ext}")))
    }

    pub async fn save(&self, id: i32, picture: Picture) -> Result<()> {
        let Picture { full, thumb, .. } = picture;
        let (full_path, thumb_path) = (self.path(id, full.mime, false)?, self.path(id, thumb.mime, true)?);
        blocking(move || {
            if let Some(dir) = full_path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| failed("making", dir, e))?;
            }
            let put = |path: &Path, file: &Encoded| write(path, &file.data);
            put(&full_path, &full).and_then(|()| put(&thumb_path, &thumb)).inspect_err(|_| {
                let _ = remove(&full_path);
            })
        })
        .await
    }

    pub async fn read(&self, id: i32, mime: &str, thumb: bool) -> Result<Vec<u8>> {
        let path = self.path(id, mime, thumb)?;
        blocking(move || {
            std::fs::read(&path).map_err(|e| {
                let missing = e.kind() == std::io::ErrorKind::NotFound;
                let e = failed("reading", &path, e);
                if missing {
                    tracing::error!("{e:?}");
                    return Error::NotFound;
                }
                e
            })
        })
        .await
    }

    /// Fine if they are gone already.
    pub async fn delete(&self, id: i32, mime: &str, thumb_mime: &str) -> Result<()> {
        let paths = [self.path(id, mime, false)?, self.path(id, thumb_mime, true)?];
        blocking(move || paths.iter().try_for_each(|p| remove(p))).await
    }
}
