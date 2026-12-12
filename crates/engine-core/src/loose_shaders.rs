// SPDX-License-Identifier: GPL-3.0-only
//! Loose replacement shaders (nv-rs#524, a fork setting: `shaders.loose`). The game takes each of its
//! shaders by name from the shader package (`Data\Shaders\shaderpackageNNN.sdp`) in
//! `BSShader::CompileVertexShaderHLSL` (`00be0fe0`) and `CompilePixelShaderHLSL` (`00be1750`). Shader
//! packs (the Vanilla Plus shaders, LOD Flicker Fix and others) ship compiled shaders under the same
//! names in `Data\Shaders\Loose\` and rely on the NVSE plugin Shader Loader, which hooks those two
//! functions and opens `Data\Shaders\Loose\<name>` first: when the file is there its bytes make the
//! shader, otherwise the package's do. The engine loads no plugin DLL, so with the setting on it does the
//! same itself; off, nothing here runs and the package's shaders are the game's.
//!
//! The behaviour follows Shader Loader's `CreateShader` (WallSoGB, Fallout-Shader-Loader, LGPL-2.1,
//! read and reimplemented here): `sprintf_s` of the path into a `MAX_PATH` buffer,
//! `FileFinder::GetFile(path, READ_ONLY, .., ARCHIVE_TYPE_SHADERS)`, the whole file read when the file is
//! good, the package used when it is not.

use std::sync::atomic::{AtomicBool, Ordering};

/// The folder Shader Loader reads, with its trailing separator.
pub const FOLDER: &[u8] = b"Data\\Shaders\\Loose\\";

/// `MAX_PATH`, the size of Shader Loader's path buffer (terminator included).
pub const MAX_PATH: usize = 260;

static ON: AtomicBool = AtomicBool::new(false);

/// Turns the loose shaders on or off for the shaders made from now on.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Whether loose shaders are looked for.
pub fn wanted() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The path looked up for the shader `name` (without terminator), with its terminator; `None` for an
/// empty name (the folder itself, never a file) and for a path that does not fit `MAX_PATH` (Shader
/// Loader's `sprintf_s` would stop the game there; the package's shader is used instead).
pub fn path(name: &[u8]) -> Option<Vec<u8>> {
    if name.is_empty() || FOLDER.len() + name.len() + 1 > MAX_PATH {
        return None;
    }
    let mut p = Vec::with_capacity(FOLDER.len() + name.len() + 1);
    p.extend_from_slice(FOLDER);
    p.extend_from_slice(name);
    p.push(0);
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_the_loose_folder_and_the_name() {
        assert_eq!(
            path(b"SLS2001.pso").unwrap(),
            b"Data\\Shaders\\Loose\\SLS2001.pso\0"
        );
        assert_eq!(path(b""), None, "the folder is no shader");
        let longest = vec![b'a'; MAX_PATH - FOLDER.len() - 1];
        assert_eq!(path(&longest).unwrap().len(), MAX_PATH);
        assert_eq!(path(&[longest, b"a".to_vec()].concat()), None);
    }
}
