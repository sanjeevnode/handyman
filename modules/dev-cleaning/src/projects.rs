//! Finding projects and their build folders.
//!
//! A project is a folder with a marker file, such as `package.json`. Only folders that
//! the project's own tools make again, sitting right next to that marker, count as build
//! folders. Python caches are the exception: they can be anywhere inside a Python project.
//! A folder called `build` with no marker beside it is never touched.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use handyman_safety::last_touched;

/// One kind of project, from the task library's table.
#[derive(Debug)]
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    /// Files that mark the folder as this kind of project.
    markers: &'static [&'static str],
    /// A file ending that marks it too, such as `csproj` for .NET.
    marker_ending: Option<&'static str>,
    /// Build folders next to the marker, removed by default. A path such as
    /// `.angular/cache` is a folder inside another.
    pub folders: &'static [&'static str],
    /// Build folders removed only when asked for, because some projects keep files there
    /// or they are slow to make again.
    pub optional: &'static [&'static str],
    /// Caches that can be anywhere inside the project.
    pub anywhere: &'static [&'static str],
    /// How the folders come back, as a sentence for the preview.
    pub restore: &'static str,
}

/// How a Python virtual environment comes back. It isn't made again on its own.
pub const VENV_RESTORE: &str = "Make it again with python -m venv and pip install.";

pub const KINDS: &[Kind] = &[
    Kind {
        id: "node",
        name: "Node.js",
        markers: &["package.json"],
        marker_ending: None,
        folders: &[
            "node_modules",
            ".next",
            ".nuxt",
            ".svelte-kit",
            ".turbo",
            ".parcel-cache",
            ".angular/cache",
        ],
        optional: &["dist", "build"],
        anywhere: &[],
        restore: "Made again by npm install and your next build.",
    },
    Kind {
        id: "flutter",
        name: "Flutter",
        markers: &["pubspec.yaml"],
        marker_ending: None,
        folders: &[".dart_tool", "build"],
        optional: &[],
        anywhere: &[],
        restore: "Made again by flutter pub get and your next build.",
    },
    Kind {
        id: "android",
        name: "Android and Gradle",
        markers: &[
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
        marker_ending: None,
        folders: &["build", ".gradle"],
        optional: &[],
        anywhere: &[],
        restore: "Made again by your next Gradle build.",
    },
    Kind {
        id: "rust",
        name: "Rust",
        markers: &["Cargo.toml"],
        marker_ending: None,
        folders: &["target"],
        optional: &[],
        anywhere: &[],
        restore: "Made again by your next cargo build.",
    },
    Kind {
        id: "python",
        name: "Python",
        markers: &["pyproject.toml", "requirements.txt", "setup.py"],
        marker_ending: None,
        folders: &[],
        optional: &[".venv", "venv"],
        anywhere: &["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache"],
        restore: "Python and its tools make these again when they run.",
    },
    Kind {
        id: "dotnet",
        name: ".NET",
        markers: &[],
        marker_ending: Some("csproj"),
        folders: &["bin", "obj"],
        optional: &[],
        anywhere: &[],
        restore: "Made again by your next dotnet build.",
    },
    Kind {
        id: "maven",
        name: "Maven",
        markers: &["pom.xml"],
        marker_ending: None,
        folders: &["target"],
        optional: &[],
        anywhere: &[],
        restore: "Made again by your next mvn package.",
    },
];

pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.id == id)
}

/// How deep a scan goes below each folder it is given.
pub const MAX_DEPTH: u32 = 8;

/// What to look for.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    /// The kinds of project to clean. Empty means all of them.
    pub kinds: Vec<&'static Kind>,
    /// Also `dist` and `build` in Node projects.
    pub also_output: bool,
    /// Also `.venv` and `venv` in Python projects.
    pub also_venvs: bool,
}

impl Wanted {
    fn wants(&self, kind: &Kind) -> bool {
        self.kinds.is_empty() || self.kinds.iter().any(|wanted| wanted.id == kind.id)
    }

    fn optional_on(&self, kind: &Kind) -> bool {
        match kind.id {
            "node" => self.also_output,
            "python" => self.also_venvs,
            _ => false,
        }
    }
}

/// A build folder found in a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFolder {
    pub path: PathBuf,
    /// Its name as the preview groups it, such as "node_modules" or ".angular/cache".
    pub name: String,
    pub kind: &'static str,
    /// How it comes back, as a sentence for the preview.
    pub restore: &'static str,
}

/// A project and its build folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub folder: PathBuf,
    /// The latest change to the project's own files: everything but its build folders,
    /// plus Git activity (`.git\index` and `.git\HEAD`).
    pub last_changed: Option<SystemTime>,
    pub build_folders: Vec<BuildFolder>,
}

/// Finds the projects under `root`, at most [`MAX_DEPTH`] folders down, and the build
/// folders `wanted` asks for. Links and junctions are never followed, `.git` is never
/// entered, and a build folder is never looked inside. `stop` is checked between folders.
pub fn find_projects(root: &Path, wanted: &Wanted, stop: &dyn Fn() -> bool) -> Vec<Project> {
    let mut scan = Scan {
        wanted,
        stop,
        found: Vec::new(),
    };
    scan.walk(root, 0, None);
    scan.found.retain(|project| !project.build_folders.is_empty());
    scan.found
}

struct Scan<'a> {
    wanted: &'a Wanted,
    stop: &'a dyn Fn() -> bool,
    found: Vec<Project>,
}

impl Scan<'_> {
    /// Looks through one folder. `python` is the Python project this folder is inside, if
    /// any. Returns the latest change to its own files, build folders not counted.
    fn walk(&mut self, dir: &Path, depth: u32, python: Option<usize>) -> Option<SystemTime> {
        if (self.stop)() {
            return None;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return None;
        };
        let mut files: Vec<(String, fs::Metadata)> = Vec::new();
        let mut folders: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            if meta.file_type().is_symlink() {
                continue;
            } else if meta.is_dir() {
                folders.push(name);
            } else {
                files.push((name, meta));
            }
        }

        let kinds: Vec<&'static Kind> = KINDS
            .iter()
            .filter(|kind| {
                files.iter().any(|(name, _)| {
                    kind.markers.iter().any(|marker| name.eq_ignore_ascii_case(marker))
                        || kind.marker_ending.is_some_and(|ending| {
                            Path::new(name)
                                .extension()
                                .is_some_and(|found| found.eq_ignore_ascii_case(ending))
                        })
                })
            })
            .collect();
        let here = (!kinds.is_empty()).then(|| {
            self.found.push(Project {
                folder: dir.to_path_buf(),
                last_changed: None,
                build_folders: Vec::new(),
            });
            self.found.len() - 1
        });
        let python = match (here, kinds.iter().any(|kind| kind.id == "python")) {
            (Some(index), true) if self.wanted.wants(kind("python").unwrap()) => Some(index),
            _ => python,
        };

        let mut newest = files.iter().filter_map(|(_, meta)| last_touched(meta)).max();
        // Folders made by the tools of this folder's projects: never part of its own files.
        let mut outputs: HashSet<String> = HashSet::new();
        for kind in &kinds {
            for folder in kind.folders.iter().chain(kind.optional) {
                outputs.insert(top(folder).to_ascii_lowercase());
            }
        }
        // Build folders to remove, next to the marker.
        if let Some(index) = here {
            for kind in kinds.iter().filter(|kind| self.wanted.wants(kind)) {
                let optional: &[&str] = if self.wanted.optional_on(kind) {
                    kind.optional
                } else {
                    &[]
                };
                for name in kind.folders.iter().chain(optional) {
                    let path = name.split('/').fold(dir.to_path_buf(), |path, part| path.join(part));
                    let is_folder = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir());
                    let known = self.found[index].build_folders.iter().any(|found| found.path == path);
                    if is_folder && !known {
                        self.found[index].build_folders.push(BuildFolder {
                            path,
                            name: (*name).to_string(),
                            kind: kind.id,
                            restore: if kind.optional.contains(name) && kind.id == "python" {
                                VENV_RESTORE
                            } else {
                                kind.restore
                            },
                        });
                    }
                }
            }
        }

        for name in folders {
            let lower = name.to_ascii_lowercase();
            let path = dir.join(&name);
            if lower == ".git" {
                for inside in ["index", "HEAD"] {
                    let touched = fs::metadata(path.join(inside))
                        .ok()
                        .and_then(|meta| last_touched(&meta));
                    newest = newest.max(touched);
                }
                continue;
            }
            if outputs.contains(&lower) {
                continue;
            }
            let python_kind = kind("python").unwrap();
            if python_kind
                .anywhere
                .iter()
                .any(|cache| cache.eq_ignore_ascii_case(&name))
            {
                if let Some(index) = python {
                    self.found[index].build_folders.push(BuildFolder {
                        path,
                        name,
                        kind: python_kind.id,
                        restore: python_kind.restore,
                    });
                }
                continue;
            }
            // Packages, environments and hidden tool folders: never the project's own work,
            // and often huge. So is a build folder Handyman was deleting when it stopped.
            if lower.starts_with('.')
                || matches!(lower.as_str(), "node_modules" | "venv" | "__pycache__")
                || lower.contains(".handyman-")
            {
                continue;
            }
            if depth < MAX_DEPTH {
                let inner = self.walk(&path, depth + 1, python);
                newest = newest.max(inner);
            }
        }

        if let Some(index) = here {
            self.found[index].last_changed = newest;
        }
        newest
    }
}

/// The first part of a path such as `.angular/cache`.
fn top(folder: &str) -> &str {
    folder.split('/').next().unwrap_or(folder)
}

/// The folder of the project a build folder belongs to: the nearest folder above it with
/// a marker file. None when no marker is found within a few folders.
pub fn project_of(build_folder: &Path) -> Option<&Path> {
    build_folder
        .ancestors()
        .skip(1)
        .take(MAX_DEPTH as usize + 2)
        .find(|dir| {
            fs::read_dir(dir).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    KINDS.iter().any(|kind| {
                        kind.markers.iter().any(|marker| name.eq_ignore_ascii_case(marker))
                            || kind.marker_ending.is_some_and(|ending| {
                                Path::new(&name)
                                    .extension()
                                    .is_some_and(|e| e.eq_ignore_ascii_case(ending))
                            })
                    })
                })
            })
        })
}

/// The latest change to a project's marker files and Git state: enough to tell that
/// someone is working on it again.
pub fn recent_activity(project: &Path) -> Option<SystemTime> {
    let mut newest = None;
    if let Ok(entries) = fs::read_dir(project) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                newest = newest.max(last_touched(&meta));
            }
        }
    }
    for inside in ["index", "HEAD"] {
        let touched = fs::metadata(project.join(".git").join(inside))
            .ok()
            .and_then(|meta| last_touched(&meta));
        newest = newest.max(touched);
    }
    newest
}

/// Folders where code usually lives on this PC, for the first-run setup and a new
/// task: under the user folder, and at the top of each drive.
pub fn code_folders(profile: Option<&Path>, drives: &[PathBuf]) -> Vec<PathBuf> {
    const UNDER_PROFILE: &[&str] = &[
        "source/repos",
        "Projects",
        "code",
        "dev",
        "src",
        "repos",
        "workspace",
        "Documents/GitHub",
        "AndroidStudioProjects",
        "StudioProjects",
        "IdeaProjects",
    ];
    const ON_A_DRIVE: &[&str] = &["Projects", "code", "dev", "src", "repos", "work", "workspace"];
    let mut found: Vec<PathBuf> = Vec::new();
    let mut add = |path: PathBuf| {
        let seen = found
            .iter()
            .any(|known| known.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy()));
        if !seen && path.is_dir() {
            found.push(path);
        }
    };
    if let Some(profile) = profile {
        for name in UNDER_PROFILE {
            add(name
                .split('/')
                .fold(profile.to_path_buf(), |path, part| path.join(part)));
        }
    }
    for drive in drives {
        for name in ON_A_DRIVE {
            add(drive.join(name));
        }
    }
    found
}

/// This PC's drives, `C:\` to `Z:\`, that are there. None outside Windows.
pub fn drives() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    ('C'..='Z')
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .filter(|root| root.is_dir())
        .collect()
}
