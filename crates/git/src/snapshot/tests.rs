//! Con repos de verdad en una carpeta temporal.

use super::*;
use crate::cli::ACTION_TIMEOUT;

/// Repo temporal con `a.txt`, `b.txt` y `sub/c.txt` confirmados.
struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("axf-foto-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sub")).expect("carpeta temporal");
        let fixture = Self { root };
        fixture.git(&["init", "-q"]);
        for path in ["a.txt", "b.txt", "sub/c.txt"] {
            fixture.write(path, "uno\n");
        }
        fixture.commit_all();
        fixture
    }

    fn repo(&self) -> Repo {
        self.repo_in("")
    }

    fn repo_in(&self, dir: &str) -> Repo {
        Repo::Local {
            git: "git".into(),
            root: self.root.join(dir),
        }
    }

    fn git(&self, args: &[&str]) {
        cli::run(&self.repo(), args, ACTION_TIMEOUT).expect("git");
    }

    fn commit_all(&self) {
        self.git(&["add", "-A"]);
        self.git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "x",
        ]);
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().expect("padre")).expect("carpeta");
        std::fs::write(path, text).expect("archivo");
    }

    fn capture(&self) -> Baseline {
        capture(&self.repo(), ACTION_TIMEOUT).expect("foto")
    }

    fn touched(&self, photo: &Baseline) -> Vec<(String, u32, u32)> {
        touched(&self.repo(), photo, ACTION_TIMEOUT)
            .expect("diferencia")
            .files
            .into_iter()
            .map(|(path, stat)| {
                let stat = stat.unwrap_or_default();
                (path, stat.added, stat.removed)
            })
            .collect()
    }
}

fn row(path: &str, added: u32, removed: u32) -> (String, u32, u32) {
    (path.to_owned(), added, removed)
}

#[test]
fn what_was_already_dirty_does_not_count() {
    let fixture = Fixture::new("sucio");
    fixture.write("a.txt", "uno\ndos\n");
    fixture.write("notas.md", "mías\n");
    fixture.write("b.txt", "preparado\n");
    fixture.git(&["add", "b.txt"]);
    let photo = fixture.capture();
    assert_eq!(fixture.touched(&photo), []);

    // Sobre un archivo ya modificado y sobre uno sin seguimiento que ya
    // existía solo cuentan las líneas nuevas.
    fixture.write("a.txt", "uno\ndos\ntres\n");
    fixture.write("notas.md", "mías\nsuyas\n");
    fixture.write("gen/out.rs", "a\nb\n");
    assert_eq!(
        fixture.touched(&photo),
        [
            row("a.txt", 1, 0),
            row("gen/out.rs", 2, 0),
            row("notas.md", 1, 0)
        ]
    );
}

#[test]
fn staging_or_committing_does_not_hide_the_changes() {
    let fixture = Fixture::new("confirma");
    let photo = fixture.capture();
    fixture.write("a.txt", "uno\ndos\n");
    fixture.write("nuevo.rs", "a\n");
    fixture.git(&["add", "-A"]);
    let expected = [row("a.txt", 1, 0), row("nuevo.rs", 1, 0)];
    assert_eq!(fixture.touched(&photo), expected);
    fixture.commit_all();
    assert_eq!(fixture.touched(&photo), expected);
}

#[test]
fn undoing_a_change_clears_it_and_deleting_counts() {
    let fixture = Fixture::new("deshace");
    fixture.write("notas.md", "mías\n");
    let photo = fixture.capture();
    fixture.write("a.txt", "otra cosa\n");
    fixture.write("a.txt", "uno\n");
    std::fs::remove_file(fixture.root.join("b.txt")).expect("borrar");
    std::fs::remove_file(fixture.root.join("notas.md")).expect("borrar");
    assert_eq!(
        fixture.touched(&photo),
        [row("b.txt", 0, 1), row("notas.md", 0, 1)]
    );
}

#[test]
fn a_project_in_a_subfolder_sees_the_whole_repo() {
    let fixture = Fixture::new("subcarpeta");
    let repo = fixture.repo_in("sub");
    fixture.write("notas.md", "mías\n");
    let photo = capture(&repo, ACTION_TIMEOUT).expect("foto");
    fixture.write("notas.md", "mías\nmás\n");
    fixture.write("otra/nueva.rs", "a\n");
    fixture.write("sub/c.txt", "dos\n");
    let paths = touched(&repo, &photo, ACTION_TIMEOUT)
        .expect("diferencia")
        .paths();
    assert_eq!(
        paths.into_iter().collect::<Vec<_>>(),
        ["notas.md", "otra/nueva.rs", "sub/c.txt"]
    );
}

#[test]
fn the_photo_leaves_the_repo_alone_and_cleans_up() {
    let fixture = Fixture::new("limpia");
    fixture.write("a.txt", "dos\n");
    fixture.write("nuevo.rs", "a\n");
    let index = fixture.root.join(".git").join("index");
    let before = std::fs::read(&index).expect("índice");
    let photo = fixture.capture();
    let file = photo.native.clone();
    assert!(file.exists());
    fixture.touched(&photo);
    assert_eq!(std::fs::read(&index).expect("índice"), before);
    drop(photo);
    assert!(!file.exists());
}

#[test]
fn a_repo_without_commits_works() {
    let fixture = Fixture::new("inicial");
    std::fs::remove_dir_all(fixture.root.join(".git")).expect("borrar .git");
    fixture.git(&["init", "-q"]);
    let photo = fixture.capture();
    assert_eq!(fixture.touched(&photo), []);
    fixture.write("z.txt", "z\n");
    assert_eq!(fixture.touched(&photo), [row("z.txt", 1, 0)]);
}

#[test]
fn touched_restricted_to_known_paths() {
    let stat = LineStat {
        added: 3,
        removed: 1,
    };
    let touched = Touched {
        files: vec![("a.rs".into(), Some(stat)), ("b.png".into(), None)],
    };
    assert_eq!(touched.total(), stat);
    let only = touched.restricted(&BTreeSet::from(["b.png".to_owned()]));
    assert_eq!(only.files, [("b.png".to_owned(), None)]);
}
