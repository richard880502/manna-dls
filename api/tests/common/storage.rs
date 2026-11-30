use std::path::{Path, PathBuf};

use manna_api::config::Config;
use manna_api::materials::ocr::OcrConfig;
use manna_api::storage::StorageConfig;
use manna_api::worksheet::images::ImageConfig;
use manna_api::AppState;
use sqlx::PgPool;

/// An isolated filesystem store, removed at the end of its test.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let path =
            std::env::temp_dir().join(format!("manna-test-{}", manna_api::auth::new_token()));
        std::fs::create_dir(&path).expect("create test storage");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn configure(
        &self,
        images: Option<ImageConfig>,
        ocr: Option<OcrConfig>,
    ) -> impl FnOnce(&mut Config) + '_ {
        move |config| {
            config.storage = StorageConfig::fs(self.0.clone());
            if let Some(images) = images {
                config.images = images;
            }
            if let Some(ocr) = ocr {
                config.ocr = ocr;
            }
        }
    }

    /// Re-create application state over the same database and files for restart tests.
    pub fn state(
        &self,
        db: &PgPool,
        images: Option<ImageConfig>,
        ocr: Option<OcrConfig>,
    ) -> AppState {
        let mut config = Config::for_tests("postgres://unused");
        self.configure(images, ocr)(&mut config);
        AppState::new(db.clone(), config)
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.files_under("")
    }

    pub fn files_under(&self, prefix: &str) -> Vec<PathBuf> {
        fn walk(path: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    out.push(path);
                }
            }
        }

        let mut out = Vec::new();
        walk(&self.0.join(prefix), &mut out);
        out
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn fake_images(change: impl FnOnce(&mut ImageConfig)) -> ImageConfig {
    let mut images = ImageConfig::fake();
    change(&mut images);
    images
}
