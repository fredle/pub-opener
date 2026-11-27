//! Publisher (.pub) parsing through libmspub, built from the vendored
//! sources. `parse` turns the bytes of a .pub file into the drawing calls
//! libmspub made, as JSON (see `cpp/pubwrap.h`); the app lays the pages out
//! from those.

use std::ffi::{c_char, c_int};

#[repr(C)]
struct PubDoc {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn pub_open(data: *const u8, len: usize, out: *mut *mut PubDoc) -> c_int;
    fn pub_events(doc: *const PubDoc, len: *mut usize) -> *const c_char;
    fn pub_close(doc: *mut PubDoc);
}

/// Why a file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a Publisher file (or a version libmspub does not know).
    NotPublisher,
    /// libmspub recognised the file but could not read it.
    Failed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::NotPublisher => "not a Publisher file",
            Error::Failed => "the Publisher file could not be read",
        })
    }
}

impl std::error::Error for Error {}

/// Parses a publication and returns libmspub's drawing calls as a JSON array.
pub fn parse(data: &[u8]) -> Result<String, Error> {
    let mut doc: *mut PubDoc = std::ptr::null_mut();
    // SAFETY: `data` is valid for the call; the wrapper catches every C++
    // exception and only writes `doc` on success.
    let code = unsafe { pub_open(data.as_ptr(), data.len(), &mut doc) };
    match code {
        0 if !doc.is_null() => {}
        1 => return Err(Error::NotPublisher),
        _ => return Err(Error::Failed),
    }
    // SAFETY: `doc` is live until `pub_close`; the bytes are copied first.
    unsafe {
        let mut len = 0usize;
        let ptr = pub_events(doc, &mut len);
        let json = if ptr.is_null() || len == 0 {
            String::from("[]")
        } else {
            String::from_utf8_lossy(std::slice::from_raw_parts(ptr as *const u8, len)).into_owned()
        };
        pub_close(doc);
        Ok(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bytes_that_are_not_a_publication() {
        assert_eq!(parse(b"").unwrap_err(), Error::NotPublisher);
        assert_eq!(parse(b"%PDF-1.7 not a pub").unwrap_err(), Error::NotPublisher);
    }

    #[test]
    fn reads_the_sample_publications() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/samples");
        for name in ["Sample.pub", "Sample98.pub", "Sample2000.pub", "Simple.pub"] {
            let data = std::fs::read(dir.join(name)).unwrap();
            let json = parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(json.starts_with('[') && json.ends_with(']'), "{name}");
            assert!(json.contains("\"startPage\""), "{name}");
        }
    }
}
