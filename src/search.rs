use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Filter,
    FuzzyFilter,
    SearchRecursive,
    FuzzySearchRecursive,
}

impl SearchMode {
    pub fn is_recursive(self) -> bool {
        matches!(self, Self::SearchRecursive | Self::FuzzySearchRecursive)
    }

    fn is_fuzzy(self) -> bool {
        matches!(self, Self::FuzzyFilter | Self::FuzzySearchRecursive)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Filter => "filtre",
            Self::FuzzyFilter => "filtre flou",
            Self::SearchRecursive => "recherche récursive",
            Self::FuzzySearchRecursive => "recherche récursive floue",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub display_name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub struct RecursiveSearch {
    cancelled: Arc<AtomicBool>,
    receiver: Receiver<io::Result<Vec<Entry>>>,
}

impl RecursiveSearch {
    pub fn start(root: PathBuf) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (sender, receiver) = mpsc::channel();

        thread::spawn(move || {
            let result = collect_recursive_inner(&root, &worker_cancelled);
            if !worker_cancelled.load(Ordering::Relaxed) {
                let _ = sender.send(result);
            }
        });

        Self {
            cancelled,
            receiver,
        }
    }

    pub fn try_recv(&self) -> Result<io::Result<Vec<Entry>>, TryRecvError> {
        self.receiver.try_recv()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Drop for RecursiveSearch {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub fn read_directory(path: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
        .map(|entry| {
            let entry = entry?;
            let metadata = entry.metadata()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            Ok(Entry {
                display_name: name.clone(),
                name,
                path: entry.path(),
                is_dir: metadata.is_dir(),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;

    sort_directory_entries(&mut entries);
    Ok(entries)
}

fn collect_recursive_inner(root: &Path, cancelled: &AtomicBool) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    let mut directories = vec![root.to_path_buf()];

    while let Some(directory) = directories.pop() {
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Recherche annulée.",
            ));
        }

        for item in fs::read_dir(&directory)? {
            if cancelled.load(Ordering::Relaxed) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Recherche annulée.",
                ));
            }
            let item = item?;
            let file_type = item.file_type()?;
            let metadata = item.metadata()?;
            let path = item.path();
            let is_dir = metadata.is_dir();
            if !is_dir && !metadata.is_file() {
                continue;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            let display_name = relative_path(root, &path);

            if is_dir && !file_type.is_symlink() {
                directories.push(path.clone());
            }
            entries.push(Entry {
                name,
                display_name,
                path,
                is_dir,
            });
        }
    }

    entries.sort_by(|left, right| {
        left.display_name
            .to_lowercase()
            .cmp(&right.display_name.to_lowercase())
    });
    Ok(entries)
}

pub fn filter_entries(entries: &[Entry], mode: SearchMode, query: &str) -> Vec<Entry> {
    if mode.is_fuzzy() {
        let mut matches: Vec<_> = entries
            .iter()
            .filter_map(|entry| fuzzy_score(&entry.name, query).map(|score| (score, entry.clone())))
            .collect();
        matches.sort_by(|(left_score, left), (right_score, right)| {
            left_score.cmp(right_score).then_with(|| {
                left.display_name
                    .to_lowercase()
                    .cmp(&right.display_name.to_lowercase())
            })
        });
        matches.into_iter().map(|(_, entry)| entry).collect()
    } else {
        let query = query.to_lowercase();
        entries
            .iter()
            .filter(|entry| entry.name.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn sort_directory_entries(entries: &mut [Entry]) {
    entries.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
}

fn fuzzy_score(candidate: &str, query: &str) -> Option<usize> {
    let candidate: Vec<char> = candidate.to_lowercase().chars().collect();
    let query: Vec<char> = query.to_lowercase().chars().collect();
    let mut next_index = 0;
    let mut previous_index = None;
    let mut score = 0;

    for character in query {
        let relative_index = candidate[next_index..]
            .iter()
            .position(|candidate| *candidate == character)?;
        let index = next_index + relative_index;
        score += match previous_index {
            Some(previous) => index - previous - 1,
            None => index,
        };
        previous_index = Some(index);
        next_index = index + 1;
    }

    Some(score)
}

#[cfg(test)]
mod tests {
    use super::{Entry, RecursiveSearch, SearchMode, collect_recursive_inner, filter_entries};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::AtomicBool,
        thread,
        time::{Duration, Instant, SystemTime},
    };

    fn entry(name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            display_name: name.to_owned(),
            path: PathBuf::from(name),
            is_dir: false,
        }
    }

    fn temporary_directory() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("chaos-fm-search-{}-{unique}", std::process::id()))
    }

    #[test]
    fn substring_filter_is_case_insensitive() {
        let entries = vec![entry("Label.txt"), entry("notes.txt")];
        let results = filter_entries(&entries, SearchMode::Filter, "lab");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Label.txt");
    }

    #[test]
    fn fuzzy_filter_matches_non_contiguous_characters() {
        let entries = vec![entry("laboratory.txt"), entry("notes.txt")];
        let results = filter_entries(&entries, SearchMode::FuzzyFilter, "lbt");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "laboratory.txt");
    }

    #[test]
    fn recursive_entries_keep_relative_paths_and_match_file_names() {
        let root = temporary_directory();
        let nested = root.join("subdir");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("label.txt"), "test").unwrap();

        let entries = collect_recursive_inner(&root, &AtomicBool::new(false)).unwrap();
        assert_eq!(entries.len(), 2);
        let results = filter_entries(&entries, SearchMode::SearchRecursive, "lab");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].display_name, "subdir/label.txt");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recursive_search_can_run_in_the_background() {
        let root = temporary_directory();
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("nested").join("file.txt"), "test").unwrap();

        let search = RecursiveSearch::start(root.clone());
        let deadline = Instant::now() + Duration::from_secs(2);
        let entries = loop {
            match search.try_recv() {
                Ok(Ok(entries)) => break entries,
                Ok(Err(error)) => panic!("recursive search failed: {error}"),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("recursive search worker stopped unexpectedly")
                }
                Err(std::sync::mpsc::TryRecvError::Empty) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(1));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    panic!("recursive search did not finish in time")
                }
            }
        };

        assert_eq!(entries.len(), 2);
        fs::remove_dir_all(root).unwrap();
    }
}
