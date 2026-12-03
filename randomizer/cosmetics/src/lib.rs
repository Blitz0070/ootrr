use ootrr_game::{bfres, byml, elink, error, files, json, murmur, rng, romfs, rsizetable, tex, zs};

#[cfg(test)]
macro_rules! parts {
    ($run:ident, $($name:ident = $k:expr),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                $run($k)
            }
        )+
    };
}

pub mod collapse;
pub mod colors;
pub mod cosmetic;
pub mod fanfare;
pub mod hash_art;
pub mod sfx;
pub mod silence;
pub mod slink;
pub mod title_logo;

#[cfg(test)]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
