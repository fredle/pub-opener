//! Compiles the vendored C and C++ sources in `../vendor` into one static
//! library: zlib (inflate only), librevenge (core, the SVG and text drawing
//! generators, and the OLE/zip streams), libmspub, the ICU stand-in and the
//! C wrapper. Needs only the MSVC toolchain; nothing is looked up on the
//! system.

use std::path::{Path, PathBuf};

const REVENGE_SOURCES: &[&str] = &[
    "RVNGBinaryData",
    "RVNGProperty",
    "RVNGPropertyList",
    "RVNGPropertyListVector",
    "RVNGString",
    "RVNGStringVector",
    "RVNGStreamImplementation",
    "RVNGOLEStream",
    "RVNGMemoryStream",
    "RVNGZipStream",
];

const MSPUB_SOURCES: &[&str] = &[
    "ColorReference",
    "Dash",
    "Fill",
    "MSPUBCollector",
    "MSPUBDocument",
    "MSPUBMetaData",
    "MSPUBParser",
    "MSPUBParser2k",
    "MSPUBParser97",
    "PolygonUtils",
    "Shadow",
    "ShapeGroupElement",
    "VectorTransformation2D",
    "libmspub_utils",
];

const ZLIB_SOURCES: &[&str] = &["adler32", "crc32", "inffast", "inflate", "inftrees", "zutil"];

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let vendor = here.join("../vendor");
    let zlib = vendor.join("zlib-1.3.1");
    let revenge = vendor.join("librevenge-0.0.5");
    let mspub = vendor.join("libmspub-0.1.4");
    let boost = vendor.join("boost-1.86.0");
    let cpp = here.join("cpp");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed=../vendor");

    let mut c = cc::Build::new();
    c.include(&zlib).warnings(false);
    for name in ZLIB_SOURCES {
        c.file(zlib.join(format!("{name}.c")));
    }
    c.compile("pubzlib");

    let mut b = cc::Build::new();
    b.cpp(true)
        .std("c++17")
        .warnings(false)
        .include(&zlib)
        .include(revenge.join("inc"))
        .include(mspub.join("inc"))
        .include(&boost)
        .include(cpp.join("icu-shim"))
        .include(&cpp)
        .define("NDEBUG", None)
        .define("BOOST_ALL_NO_LIB", None)
        .define("_CRT_SECURE_NO_WARNINGS", None)
        .define("_USE_MATH_DEFINES", None);
    // `PUB_DEBUG=1 cargo build` prints libmspub's parser messages to stderr.
    println!("cargo:rerun-if-env-changed=PUB_DEBUG");
    if std::env::var_os("PUB_DEBUG").is_some() {
        b.define("DEBUG", None);
    }
    if b.get_compiler().is_like_msvc() {
        b.flag("/EHsc").flag("/bigobj").flag("/utf-8");
    }
    add(&mut b, &revenge.join("src/lib"), REVENGE_SOURCES);
    add(&mut b, &mspub.join("src/lib"), MSPUB_SOURCES);
    b.file(cpp.join("icu-shim/icu_shim.cpp"));
    b.file(cpp.join("pubwrap.cpp"));
    b.compile("mspub");
}

fn add(b: &mut cc::Build, dir: &Path, names: &[&str]) {
    for name in names {
        b.file(dir.join(format!("{name}.cpp")));
    }
}
