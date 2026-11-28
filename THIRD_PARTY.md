# Third-party software

PUB Opener includes the following open-source software. Their licence files
are kept next to their sources in `vendor/`.

## Compiled into the app from `vendor/`

| Component | Version | Licence | Where |
|---|---|---|---|
| libmspub (Document Liberation Project) | 0.1.4 | MPL-2.0 | `vendor/libmspub-0.1.4/COPYING.MPL` |
| librevenge (Document Liberation Project) | 0.0.5 | MPL-2.0 or LGPL-2.1+ (used under MPL-2.0) | `vendor/librevenge-0.0.5/COPYING.MPL`, `COPYING.LGPL` |
| Boost C++ Libraries (header subset) | 1.86.0 | Boost Software License 1.0 | `vendor/boost-1.86.0/LICENSE_1_0.txt` |
| zlib (inflate only) | 1.3.1 | zlib licence | `vendor/zlib-1.3.1/LICENSE` |

The sources are the official release tarballs:

- https://dev-www.libreoffice.org/src/libmspub-0.1.4.tar.xz
- https://dev-www.libreoffice.org/src/librevenge-0.0.5.tar.bz2
- https://archives.boost.io/release/1.86.0/source/boost_1_86_0.tar.bz2
- https://github.com/madler/zlib/releases/download/v1.3.1/zlib-1.3.1.tar.gz

Only the library sources (`inc/`, `src/lib/`) and licence files of libmspub
and librevenge are kept; the build system, tools and tests are left out.
The Boost subset is exactly the headers the compiler reads when building
these sources (found with MSVC's `/showIncludes`), plus `boost/config/`.

### Changes to the MPL-2.0 sources

One change to libmspub, recorded in `vendor/patches/`:

- `libmspub-metadata-exception.patch`: `MSPUBParser::parse` no longer fails
  the whole document when reading the document summary (title, author)
  throws. The original comment already says metadata must not fail a
  parse; a short `DocumentSummaryInformation` stream made it throw, so some
  ordinary Publisher 2003 files would not open at all.

### Not vendored: ICU

libmspub normally needs ICU for code page conversion, charset detection and
locale names. `mspub-sys/cpp/icu-shim/` is a small stand-in written for this
app that implements the handful of ICU functions libmspub calls over the
Windows API (`MultiByteToWideChar`, `LCIDToLocaleName`). It is not ICU code.

## Rust crates

The Rust dependencies are listed in `Cargo.lock`. The main ones are eframe
and egui (MIT or Apache-2.0), resvg, usvg, svg2pdf and pdf-writer (MIT or
Apache-2.0), tiny-skia (BSD-3-Clause), fontdb and rustybuzz (MIT),
ttf-parser and image (MIT or Apache-2.0), ed25519-dalek (BSD-3-Clause),
velopack and rfd (MIT), windows (MIT or Apache-2.0) and cc (MIT or
Apache-2.0, build only).

## Test files (not shipped)

`tests/samples/*.pub` come from the Apache POI project's test data
(https://github.com/apache/poi/tree/trunk/test-data/publisher), Apache
License 2.0. They are used only by the tests and are not part of the app.
