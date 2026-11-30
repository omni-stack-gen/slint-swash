// Copyright © SixtyFPS GmbH <info@slint.dev>
// SPDX-License-Identifier: GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0

use core::num::NonZeroUsize;
use std::ffi::OsString;
use std::sync::LazyLock;

pub struct CacheLimits {
    pub image_bytes: NonZeroUsize,
    pub svg_bytes: NonZeroUsize,
    pub svg_entries: NonZeroUsize,
    pub glyph_bytes: NonZeroUsize,
}

impl CacheLimits {
    fn read(get: impl Fn(&str) -> Option<OsString>) -> Result<Self, &'static str> {
        let limit = |name: &'static str, default: usize, unit| {
            let value = match get(name) {
                None => default,
                Some(value) => value.to_str().and_then(|s| s.parse::<usize>().ok()).ok_or(name)?,
            };
            value.checked_mul(unit).and_then(NonZeroUsize::new).ok_or(name)
        };
        Ok(Self {
            image_bytes: limit("SLINT_IMAGE_CACHE_KIB", 5120, 1024)?,
            svg_bytes: limit("SLINT_SVG_CACHE_KIB", 2048, 1024)?,
            svg_entries: limit("SLINT_SVG_CACHE_ENTRIES", 32, 1)?,
            glyph_bytes: limit("SLINT_GLYPH_CACHE_KIB", 1024, 1024)?,
        })
    }

    pub fn configured() -> Result<&'static Self, &'static str> {
        static LIMITS: LazyLock<Result<CacheLimits, &'static str>> =
            LazyLock::new(|| CacheLimits::read(|name| std::env::var_os(name)));
        LIMITS.as_ref().map_err(|name| *name)
    }

    pub fn get() -> &'static Self {
        Self::configured().unwrap_or_else(|name| panic!("invalid cache budget in {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    #[cfg_attr(miri, ignore)] // Miri cannot spawn the child test process.
    fn invalid_cache_budget_names_the_variable_at_platform_startup() {
        const KEY: &str = "SLINT_SVG_CACHE_ENTRIES";
        if std::env::var_os("SLINT_TEST_INVALID_BUDGET_CHILD").is_none() {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .arg("invalid_cache_budget_names_the_variable_at_platform_startup")
                    .env("SLINT_TEST_INVALID_BUDGET_CHILD", "1")
                    .env(KEY, "0")
                    .status()
                    .unwrap()
                    .success()
            );
            return;
        }
        struct Platform;
        impl crate::platform::Platform for Platform {
            fn create_window_adapter(
                &self,
            ) -> Result<alloc::rc::Rc<dyn crate::platform::WindowAdapter>, crate::api::PlatformError>
            {
                unreachable!()
            }
        }
        let error = crate::platform::set_platform(alloc::boxed::Box::new(Platform)).unwrap_err();
        assert!(error.to_string().contains(KEY));
        assert!(alloc::format!("{error:?}").contains(KEY));
    }

    #[test]
    fn budgets_override_independently_in_their_own_units() {
        let defaults = CacheLimits::read(|_| None).unwrap();
        assert_eq!(defaults.image_bytes.get(), 5 * 1024 * 1024);
        assert_eq!(defaults.glyph_bytes.get(), 1024 * 1024);
        assert_eq!(defaults.svg_entries.get(), 32);
        assert_eq!(defaults.svg_bytes.get(), 2 * 1024 * 1024);
        for (i, key) in [
            "SLINT_IMAGE_CACHE_KIB",
            "SLINT_SVG_CACHE_KIB",
            "SLINT_SVG_CACHE_ENTRIES",
            "SLINT_GLYPH_CACHE_KIB",
        ]
        .into_iter()
        .enumerate()
        {
            let limits = CacheLimits::read(|name| (name == key).then(|| "3".into())).unwrap();
            let mut expected = [
                defaults.image_bytes,
                defaults.svg_bytes,
                defaults.svg_entries,
                defaults.glyph_bytes,
            ];
            expected[i] = NonZeroUsize::new(if i == 2 { 3 } else { 3072 }).unwrap();
            assert_eq!(
                [limits.image_bytes, limits.svg_bytes, limits.svg_entries, limits.glyph_bytes],
                expected
            );
            for bad in ["", "0", "-1", "3.5", "18446744073709551616"] {
                assert_eq!(
                    CacheLimits::read(|name| (name == key).then(|| bad.into())).err(),
                    Some(key)
                );
            }
        }
        assert!(
            CacheLimits::read(
                |key| (key == "SLINT_IMAGE_CACHE_KIB").then(|| usize::MAX.to_string().into())
            )
            .is_err()
        );
    }
}
