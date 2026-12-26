use super::*;

const SETTLE: Duration = Duration::from_millis(700);

struct CountedWatch {
    watch: WatchProcess,
    stats: PathBuf,
    cache: PathBuf,
}

impl CountedWatch {
    fn start(project: &TempProject, tag: &str, extra: &[&str]) -> Self {
        let cache = make_temp_dir(tag);
        let stats = cache.with_extension("stats");
        let mut watch = WatchProcess::spawn(
            project.path(),
            &cache,
            extra,
            &[("NOSE_CACHE_STATS", "1")],
            fs::File::create(&stats).unwrap().into(),
        );
        watch.next("initial snapshot");
        thread::sleep(SETTLE);
        Self {
            watch,
            stats,
            cache,
        }
    }

    fn analyses(&self) -> usize {
        let stats = fs::read_to_string(&self.stats).unwrap();
        stats.matches("[detection]").count()
    }

    fn assert_idle(&mut self, reason: &str, change: impl FnOnce()) {
        let before = self.analyses();
        change();
        thread::sleep(SETTLE);
        assert_eq!(self.analyses(), before, "{reason} must not reconcile");
        assert!(
            self.watch.lines.try_recv().is_err(),
            "{reason} must be quiet"
        );
    }

    fn assert_emits(&mut self, project: &TempProject, reason: &str, change: impl FnOnce()) {
        change();
        let revision = self.watch.next(reason);
        assert_same_analysis(&revision["snapshot"], &clean_dashboard(project.path()));
        while self.watch.lines.recv_timeout(SETTLE).is_ok() {}
    }
}

impl Drop for CountedWatch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.cache);
        let _ = fs::remove_file(&self.stats);
    }
}

#[test]
fn saves_without_changes_do_not_reconcile() {
    let project = project("watch_noop_save");
    let mut watch = CountedWatch::start(&project, "watch_noop_save_cache", &[]);
    watch.assert_idle("one save without changes", || {
        write_leaf_edit(&project, "b.py", SECOND);
    });
    watch.assert_idle("two saves without changes", || {
        write_leaf_edit(&project, "a.py", FIRST);
        write_leaf_edit(&project, "b.py", SECOND);
    });
    watch.assert_emits(&project, "a real edit after no-op saves", || {
        write_leaf_edit(&project, "b.py", CHANGED);
    });
    watch.assert_idle("a save that repeats the last edit", || {
        write_leaf_edit(&project, "b.py", CHANGED);
    });
}

#[test]
fn ignored_changes_do_not_reconcile_until_they_are_unignored() {
    let project = project("watch_ignored");
    project.write(".gitignore", "build/\n*.gen.py\n");
    fs::create_dir(project.path().join("build")).unwrap();
    let mut watch = CountedWatch::start(&project, "watch_ignored_cache", &[]);
    watch.assert_idle("changes below an ignored directory", || {
        project.write("build/c.py", CHANGED);
        project.write("build/data.json", "{}");
        project.write("build/pkg/README.md", "# Text\n");
    });
    watch.assert_idle("a file ignored by name", || {
        project.write("d.gen.py", CHANGED);
    });
    watch.assert_emits(&project, "a rename out of an ignored directory", || {
        let from = project.path().join("build/c.py");
        fs::rename(from, project.path().join("c.py")).unwrap();
    });
    watch.assert_emits(&project, "a .gitignore edit that unignores a file", || {
        project.write(".gitignore", "build/\n");
    });
    watch.assert_emits(&project, "an edit to the unignored file", || {
        project.write("d.gen.py", CHANGED_FIRST);
    });
}
