//! A Workspace: the Folders a window works in, and the Places yap reads their files from: each
//! Folder, its submodules, and the Worktrees of their repositories (ADR 0007).

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::outside::{OutsideError, check_outside};
use crate::place::{Change, Place, PlaceError, git, path_in, split_nul};

/// How long yap trusts which Places a Workspace has before it looks again: Worktrees and
/// submodules come and go without telling anyone, and finding them takes a few git commands.
const PLACES_TTL: Duration = Duration::from_secs(2);

/// One Folder of a Workspace, as you listed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Where it is on disk.
    pub path: PathBuf,
    /// Its Badge, when it isn't the name of the folder on disk.
    pub name: Option<String>,
}

impl Folder {
    /// The Folder at `path`, named as it is on disk.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), name: None }
    }
}

/// A Place in a Workspace, and what it's called there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub place: Place,
    /// What its name shows: its Badges, or the Workspace root's own name.
    pub name: String,
    /// What says where its files are from: none for the main checkout of the Workspace root.
    pub badges: Vec<String>,
    /// The top of the Worktree it's in, unless it's in a main checkout.
    pub worktree: Option<PathBuf>,
    /// The Place it's a submodule of.
    parent: Option<PathBuf>,
}

/// A part of a Workspace a search can be narrowed to: a Folder with its submodules, a submodule,
/// or a Worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    /// The roots of the Places in it.
    pub roots: Vec<PathBuf>,
}

/// A file of a Workspace: the root of its Place, its path inside it, and its Change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFile {
    pub root: PathBuf,
    pub path: String,
    pub change: Option<Change>,
}

/// The Places of a Workspace at one moment: those in main checkouts first, then those in
/// Worktrees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    members: Vec<Member>,
}

impl Places {
    /// Every Place, with what it's called.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// What a search can be narrowed to: the Folders, their submodules, then the Worktrees.
    pub fn scopes(&self) -> Vec<Scope> {
        let mut scopes: Vec<Scope> = Vec::new();
        for member in self.members.iter().filter(|m| m.worktree.is_none()) {
            let mut roots = vec![member.place.root().to_path_buf()];
            // A submodule is listed after what it's inside of.
            for m in self.members.iter().filter(|m| m.worktree.is_none()) {
                if m.parent.as_ref().is_some_and(|p| roots.contains(p)) && !roots.contains(&m.place.root().into()) {
                    roots.push(m.place.root().to_path_buf());
                }
            }
            scopes.push(Scope { name: member.name.clone(), roots });
        }
        let mut worktrees: Vec<(&Path, Scope)> = Vec::new();
        for member in &self.members {
            let Some(top) = member.worktree.as_deref() else { continue };
            let root = member.place.root().to_path_buf();
            match worktrees.iter_mut().find(|(t, _)| *t == top) {
                Some((_, scope)) => scope.roots.push(root),
                None => worktrees.push((top, Scope { name: member.name.clone(), roots: vec![root] })),
            }
        }
        scopes.extend(worktrees.into_iter().map(|(_, scope)| scope));
        scopes
    }

    /// The innermost Place `full` is in or the root of, given with every link resolved.
    pub fn holding(&self, full: &Path) -> Option<&Member> {
        self.members
            .iter()
            .filter(|m| full.starts_with(m.place.root()))
            .max_by_key(|m| m.place.root().components().count())
    }

    /// The Place whose root is `root`.
    pub(crate) fn at(&self, root: &Path) -> Option<&Member> {
        self.members.iter().find(|m| m.place.root() == root)
    }
}

/// Where a file is, seen from a Workspace (#24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAt {
    /// In a Place of the Workspace, at `path` in it.
    Inside { place: Place, path: String },
    /// Anywhere else: the file's absolute path, links resolved.
    Outside(PathBuf),
}

/// The Folders a window works in (ADR 0004).
pub struct Workspace {
    folders: Vec<Folder>,
    /// The root's path, with every link resolved.
    root: PathBuf,
    /// What the search leaves out, in each Place.
    ignore: Gitignore,
    places: Mutex<Option<(Instant, Arc<Places>)>>,
}

impl Workspace {
    /// The Workspace of one Folder: `dir`, widened to the git checkout it's in.
    pub fn of_folder(dir: &Path) -> Result<Self, PlaceError> {
        let place = Place::find(dir)?;
        Self::new(vec![Folder::new(place.root())])
    }

    /// The Workspace of `folders`, the first being its root, which must exist. Another one that
    /// doesn't joins once it appears.
    pub fn new(folders: Vec<Folder>) -> Result<Self, PlaceError> {
        let first = folders.first().ok_or(PlaceError::NoFolders)?;
        let root = Place::at(&first.path)?.root().to_path_buf();
        Ok(Self { folders, root, ignore: Gitignore::empty(), places: Mutex::default() })
    }

    /// The Workspace of a window opened only to show a file (#24): no Folders, so nothing to
    /// search, and no History. New Terminals start in `home`.
    pub fn without_folders(home: &Path) -> Self {
        let root = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
        Self { folders: Vec::new(), root, ignore: Gitignore::empty(), places: Mutex::default() }
    }

    /// The Workspace with the files that `patterns` match (as in `.gitignore`, inside each Place)
    /// left out of `files`. Patterns that can't be read match nothing.
    pub fn ignoring(mut self, patterns: &[String]) -> Self {
        let mut builder = GitignoreBuilder::new("");
        for pattern in patterns {
            // Best effort: the Workspace file's reader has already said which ones are bad.
            let _ = builder.add_line(None, pattern);
        }
        self.ignore = builder.build().unwrap_or_else(|_| Gitignore::empty());
        self
    }

    /// The Folders, as they were listed.
    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// The Workspace root: where new Terminals start.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The Workspace's Places, at most `PLACES_TTL` old.
    pub fn places(&self) -> Arc<Places> {
        let known = self.places.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match known {
            Some((at, places)) if at.elapsed() < PLACES_TTL => places,
            _ => self.look_again(),
        }
    }

    /// The Workspace's Places right now.
    fn look_again(&self) -> Arc<Places> {
        // Without the lock: git takes a moment, and the Places known so far still answer others.
        let places = Arc::new(find_places(&self.folders));
        *self.places.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), Arc::clone(&places)));
        places
    }

    /// The Place at `root`, which must be one of the Workspace's: the page names Places by their
    /// root, and can't make one up.
    pub fn place(&self, root: &Path) -> Result<Place, PlaceError> {
        let found = |places: &Places| places.at(root).map(|m| m.place.clone());
        let known = self.places.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // One it knows that's still there needs no git.
        let known = known.and_then(|(_, places)| found(&places)).filter(|place| place.root().is_dir());
        known.or_else(|| found(&self.look_again())).ok_or_else(|| PlaceError::Gone(root.to_path_buf()))
    }

    /// The Place a History opens on: the Workspace root's, else the first one in git. `None` when
    /// no Folder is in git.
    pub fn history_place(&self) -> Option<Place> {
        self.places().members.iter().map(|m| &m.place).find(|place| place.in_git()).cloned()
    }

    /// Every file in the Workspace, once each, with its Change: main checkouts first, then
    /// Worktrees, each Place's files sorted by path.
    pub fn files(&self) -> Vec<ListedFile> {
        let places = self.look_again();
        let listed: Vec<_> = std::thread::scope(|scope| {
            let listing: Vec<_> =
                places.members.iter().map(|member| scope.spawn(|| list(member, &places.members))).collect();
            listing.into_iter().map(|thread| thread.join().unwrap_or_default()).collect()
        });
        listed
            .into_iter()
            .flatten()
            .filter(|f| !self.ignore.matched_path_or_any_parents(&f.path, false).is_ignore())
            .collect()
    }

    /// The Place and path of `printed`, a path a Program printed while in `from`, if it names a
    /// file: relative to `from` or to a Folder, absolute, or starting with `~/`. A file outside the
    /// Workspace is named with an empty root and its absolute path (#24). `None` for anything
    /// else (a folder, or no file at all).
    pub fn locate(&self, printed: &str, from: &Path) -> Option<(PathBuf, String)> {
        let printed = printed.strip_prefix("./").unwrap_or(printed);
        let candidates: Vec<PathBuf> = if let Some(home_relative) = printed.strip_prefix("~/") {
            vec![PathBuf::from(std::env::var_os("HOME")?).join(home_relative)]
        } else if Path::new(printed).is_absolute() {
            vec![PathBuf::from(printed)]
        } else {
            std::iter::once(from)
                .chain(self.folders.iter().map(|f| f.path.as_path()))
                .map(|d| d.join(printed))
                .collect()
        };
        let places = self.places();
        candidates.into_iter().find_map(|candidate| {
            // The check `yap open` makes, so a link is offered only for a file a Card can show.
            let full = check_outside(&candidate).ok()?;
            match places.holding(&full) {
                Some(member) => {
                    let root = member.place.root();
                    Some((root.to_path_buf(), inside(&full, root)?))
                }
                None => Some((PathBuf::new(), full.to_string_lossy().into_owned())),
            }
        })
    }

    /// Where the file at `full`, an absolute path, is: in the Workspace, else outside it, when a Card
    /// can show it (#24).
    pub fn file_at(&self, full: &Path) -> Result<FileAt, OutsideError> {
        if !full.is_absolute() {
            return Err(OutsideError::NotAbsolute(full.to_path_buf()));
        }
        match self.path_of(full) {
            Ok((place, path)) => Ok(FileAt::Inside { place, path }),
            // Only "not in the Workspace" makes it an outside file; anything else is what's wrong.
            Err(PlaceError::Outside(_)) => check_outside(full).map(FileAt::Outside),
            Err(e) => Err(e.into()),
        }
    }

    /// The Place holding `full`, an absolute path, and its path inside it (empty for the Place's
    /// root), once links are resolved. The file needn't exist (the History of a deleted file).
    pub fn path_of(&self, full: &Path) -> Result<(Place, String), PlaceError> {
        let outside = || PlaceError::Outside(full.display().to_string());
        // Links are resolved in the part that exists; the rest is taken as written.
        let mut existing = full;
        let mut rest = Vec::new();
        while !existing.exists() {
            rest.push(existing.file_name().ok_or_else(outside)?);
            existing = existing.parent().ok_or_else(outside)?;
        }
        let mut resolved = existing.canonicalize().map_err(|_| outside())?;
        for part in rest.into_iter().rev() {
            resolved.push(part);
        }
        // Looked for again: an Agent may just have made the Worktree it shows a file of.
        let places = self.look_again();
        let place = &places.holding(&resolved).ok_or_else(outside)?.place;
        let path = inside(&resolved, place.root()).ok_or_else(outside)?;
        Ok((place.clone(), path))
    }
}

/// The path of `file` as an Agent in `working_dir` can open it: relative to it when the file is
/// inside, else absolute.
pub fn reference_path(file: &Path, working_dir: Option<&Path>) -> String {
    let relative = working_dir.and_then(|dir| file.strip_prefix(dir).ok());
    match relative {
        Some(path) if path.as_os_str().is_empty() => ".".to_owned(),
        Some(path) => path.to_string_lossy().into_owned(),
        None => file.to_string_lossy().into_owned(),
    }
}

/// `full`'s path inside `root`, with `/` between folders.
fn inside(full: &Path, root: &Path) -> Option<String> {
    let parts = full.strip_prefix(root).ok()?.components().map(|c| match c {
        Component::Normal(part) => Some(part.to_string_lossy()),
        _ => None,
    });
    Some(parts.collect::<Option<Vec<_>>>()?.join("/"))
}

/// The files of `member`, without those of the Places inside it. Best effort: a Place that can't
/// be listed (a Worktree removed just now) doesn't hide the files of the others.
fn list(member: &Member, all: &[Member]) -> Vec<ListedFile> {
    let root = member.place.root();
    let nested: Vec<String> =
        all.iter().filter_map(|m| inside(m.place.root(), root)).filter(|path| !path.is_empty()).collect();
    let in_nested = |path: &str| {
        nested
            .iter()
            .any(|n| path.strip_prefix(n.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
    };
    let files = member.place.files().unwrap_or_else(|e| {
        eprintln!("yap: can't list the files in {}: {e}", root.display());
        Vec::new()
    });
    files
        .into_iter()
        .filter(|f| !in_nested(&f.path))
        .map(|f| ListedFile { root: root.to_path_buf(), path: f.path, change: f.change })
        .collect()
}

/// A Place while it's being found: `parts` are its Badges to be, each with the folder it's the
/// name of.
#[derive(Clone)]
struct Found {
    place: Place,
    parts: Vec<(String, PathBuf)>,
    worktree: Option<PathBuf>,
    parent: Option<PathBuf>,
}

fn find_places(folders: &[Folder]) -> Places {
    let mut seen = HashSet::new();
    let mut found: Vec<Found> = Vec::new();
    for (i, folder) in folders.iter().enumerate() {
        // One that doesn't exist joins once it appears.
        let Ok(place) = Place::at(&folder.path) else { continue };
        if seen.insert(place.root().to_path_buf()) {
            let name = folder.name.clone().unwrap_or_else(|| name_of(place.root()));
            let parts = if i == 0 { Vec::new() } else { vec![(name, place.root().to_path_buf())] };
            found.push(Found { place, parts, worktree: None, parent: None });
        }
    }
    let listed = found.len();
    for i in 0..listed {
        let folder = found[i].clone();
        add_submodules(&folder, &mut seen, &mut found);
    }
    // A Folder that's a submodule of another one is inside it all the same.
    link_listed_submodules(&mut found, listed);
    for member in found.clone() {
        for top in worktrees_of(&member.place) {
            let Ok(place) = Place::at(&top.join(member.place.prefix())) else { continue };
            if !seen.insert(place.root().to_path_buf()) {
                continue;
            }
            let mut parts = member.parts.clone();
            parts.push((name_of(&top), top.clone()));
            let copy = Found { place, parts, worktree: Some(top), parent: None };
            found.push(copy.clone());
            add_submodules(&copy, &mut seen, &mut found);
        }
    }
    let root_name = folders.first().and_then(|f| f.name.clone());
    let badges = badges_of(&found);
    let named: HashSet<String> = badges.iter().map(|b| b.join(" ")).collect();
    let members = found.into_iter().zip(badges).map(|(f, badges)| {
        let name = if badges.is_empty() {
            // The root has no Badge, but the pickers name it too.
            let root = f.place.root();
            let longer = (2..=root.components().count()).map(|depth| last_parts(root, depth));
            let mut names = std::iter::once(root_name.clone().unwrap_or_else(|| name_of(root))).chain(longer);
            names.find(|name| !named.contains(name)).unwrap_or_else(|| name_of(root))
        } else {
            badges.join(" ")
        };
        Member { place: f.place, name, badges, worktree: f.worktree, parent: f.parent }
    });
    Places { members: members.collect() }
}

/// Adds the checked-out submodules of `within` to `found`, and theirs.
fn add_submodules(within: &Found, seen: &mut HashSet<PathBuf>, found: &mut Vec<Found>) {
    for dir in submodules_of(&within.place) {
        let Ok(place) = Place::at(&dir) else { continue };
        if !seen.insert(place.root().to_path_buf()) {
            continue;
        }
        let root = place.root().to_path_buf();
        let mut parts = vec![(name_of(&root), root)];
        if let Some(top) = &within.worktree {
            parts.push((name_of(top), top.clone()));
        }
        let parent = Some(within.place.root().to_path_buf());
        let submodule = Found { place, parts, worktree: within.worktree.clone(), parent };
        found.push(submodule.clone());
        add_submodules(&submodule, seen, found);
    }
}

/// Gives each of the first `listed` Places of `found` the one it's a submodule of, if any.
fn link_listed_submodules(found: &mut [Found], listed: usize) {
    if listed < 2 {
        return;
    }
    let parents: HashMap<PathBuf, PathBuf> = found
        .iter()
        .flat_map(|f| submodules_of(&f.place).into_iter().map(|dir| (dir, f.place.root().to_path_buf())))
        .collect();
    for folder in &mut found[..listed] {
        folder.parent = parents.get(folder.place.root()).cloned();
    }
}

/// The folders of `place`'s checked-out submodules.
fn submodules_of(place: &Place) -> Vec<PathBuf> {
    let depth = Path::new(place.prefix()).components().count();
    let top = place.root().ancestors().nth(depth);
    // Spares most Places a listing of every file.
    if !place.in_git() || !top.is_some_and(|top| top.join(".gitmodules").is_file()) {
        return Vec::new();
    }
    let Ok(listed) = git(place.root(), &["ls-files", "-z", "--stage"]) else { return Vec::new() };
    // `<mode> <hash> <stage>\t<path>`, the mode being 160000 for a submodule.
    let paths = split_nul(&listed).filter(|entry| entry.starts_with("160000 ")).filter_map(|e| e.split_once('\t'));
    paths.map(|(_, path)| place.root().join(path)).filter(|dir| dir.join(".git").exists()).collect()
}

/// The tops of the other checkouts of `place`'s repository, when `place` is in its main one.
fn worktrees_of(place: &Place) -> Vec<PathBuf> {
    if !place.in_git() {
        return Vec::new();
    }
    let dirs = git(place.root(), &["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"]);
    let in_main = dirs.is_ok_and(|printed| {
        let printed = String::from_utf8_lossy(&printed).into_owned();
        let mut lines = printed.lines();
        lines.next() == lines.next()
    });
    if !in_main {
        return Vec::new();
    }
    let Ok(listed) = git(place.root(), &["worktree", "list", "--porcelain", "-z"]) else { return Vec::new() };
    // The main checkout comes first.
    let tops = split_nul(&listed).filter_map(|line| line.strip_prefix("worktree ")).skip(1);
    tops.map(|top| path_in(top.as_bytes())).filter_map(|top| top.canonicalize().ok()).collect()
}

/// The Badges of each of `found`: the names in its parts, with enough of their paths where two
/// Places would have the same ones.
fn badges_of(found: &[Found]) -> Vec<Vec<String>> {
    let names = |parts: &[(String, PathBuf)], depth: usize| -> Vec<String> {
        let named = |(name, path): &(String, PathBuf)| if depth == 1 { name.clone() } else { last_parts(path, depth) };
        parts.iter().map(named).collect()
    };
    let deepest = found.iter().map(|f| f.place.root().components().count()).max().unwrap_or(1);
    let mut badges: Vec<Vec<String>> = found.iter().map(|f| names(&f.parts, 1)).collect();
    for depth in 2..=deepest {
        let mut counts: HashMap<Vec<String>, usize> = HashMap::new();
        for b in badges.iter().filter(|b| !b.is_empty()) {
            *counts.entry(b.clone()).or_default() += 1;
        }
        let clashing: Vec<usize> =
            (0..found.len()).filter(|i| counts.get(&badges[*i]).is_some_and(|n| *n > 1)).collect();
        if clashing.is_empty() {
            break;
        }
        for i in clashing {
            badges[i] = names(&found[i].parts, depth);
        }
    }
    badges
}

/// The last `depth` folders of `path`.
fn last_parts(path: &Path, depth: usize) -> String {
    let parts: Vec<_> = path.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    parts[parts.len().saturating_sub(depth)..].join("/")
}

/// The name of the folder at `path`.
fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned())
}
