use super::{FileRequest, FileTask, Session, reason};
use exegp_compat::{Catalog, Deck};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(super) struct Draft {
    pub path: Option<PathBuf>,
    pub saved: Option<Deck>,
    source_text: Option<String>,
}

impl Draft {
    pub fn untitled() -> Self {
        Self {
            path: None,
            saved: None,
            source_text: None,
        }
    }

    pub fn dirty(&self, deck: Deck) -> bool {
        if self.path.is_none() {
            deck != Deck::default()
        } else {
            self.saved != Some(deck)
        }
    }

    fn destination(&self) -> Result<&Path, String> {
        self.path
            .as_deref()
            .ok_or_else(|| "请先选择保存位置".into())
    }

    fn blank(path: PathBuf) -> Result<Self, String> {
        if !path
            .file_name()
            .is_some_and(|s| s.to_string_lossy().ends_with(".gp.toml"))
        {
            return Err("构筑文件名应以 .gp.toml 结尾".into());
        }
        Ok(Self {
            path: Some(path),
            saved: None,
            source_text: None,
        })
    }

    pub fn open(path: PathBuf, catalog: &Catalog) -> Result<Self, String> {
        let mut draft = Self::blank(path)?;
        draft.source_text = draft.read_text()?;
        if let Some(text) = &draft.source_text {
            let deck: Deck = toml::from_str(text).map_err(|e| e.to_string())?;
            deck.validate(catalog).map_err(reason)?;
            draft.saved = Some(deck);
        }
        Ok(draft)
    }

    fn read_text(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(self.destination()?) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save(&mut self, deck: Deck) -> Result<(), String> {
        let text = toml::to_string_pretty(&deck).map_err(|e| e.to_string())?;
        let path = self.destination()?;
        let write = || -> io::Result<NamedTempFile> {
            let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
            tmp.write_all(text.as_bytes())?;
            tmp.as_file().sync_all()?;
            Ok(tmp)
        };
        let tmp = write().map_err(|e| e.to_string())?;
        if self.source_text.is_some() {
            // An external edit may change only formatting or comments.
            if self.read_text()? != self.source_text {
                return Err("文件已被其他程序修改，请先导出副本或重新打开".into());
            }
            tmp.persist(path).map_err(|e| e.to_string())?;
        } else {
            tmp.persist_noclobber(path).map_err(|e| e.to_string())?;
        }
        self.source_text = Some(text);
        self.saved = Some(deck);
        Ok(())
    }

    pub fn directory(&self) -> PathBuf {
        self.path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_owned)
            .or_else(std::env::home_dir)
            .unwrap_or_default()
    }

    fn existing(path: PathBuf, catalog: &Catalog) -> Result<(Self, Deck), String> {
        let draft = Self::open(path, catalog)?;
        let deck = draft.saved.ok_or("找不到构筑文件")?;
        Ok((draft, deck))
    }

    fn fresh(path: PathBuf) -> Result<Self, String> {
        if !path.parent().is_some_and(Path::is_dir) {
            return Err("请选择已有的文件夹".into());
        }
        if path.try_exists().map_err(|e| e.to_string())? {
            return Err("文件已存在，请改用新名称".into());
        }
        Self::blank(path)
    }
}

pub fn neighbors(directory: &Path) -> Vec<slint::SharedString> {
    let mut names: Vec<_> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".gp.toml") || name.to_ascii_lowercase().ends_with(".sav"))
        .collect();
    names.sort();
    names.into_iter().map(Into::into).collect()
}

pub fn browse(directory: &Path, task: FileTask) -> slint::SharedString {
    let dialog = rfd::FileDialog::new().set_directory(directory);
    let selected = match task {
        FileTask::Open => dialog.add_filter("GP 构筑", &["toml"]).pick_file(),
        FileTask::ImportDeck => dialog
            .add_filter("GP 构筑或存档", &["toml", "sav"])
            .pick_file(),
        FileTask::Create | FileTask::ExportCopy | FileTask::SaveAs => {
            dialog.set_file_name("deck.gp.toml").save_file()
        }
    };
    selected
        .and_then(|path| path.to_str().map(Into::into))
        .unwrap_or_default()
}

impl Session {
    pub fn manage(&mut self, request: FileRequest) -> Result<(), String> {
        use FileTask::*;
        let name = request.name.as_str();
        if name.trim().is_empty() {
            return Err("请填写文件名".into());
        }
        let mut path = self.draft.directory().join(name);
        if !path.is_absolute() {
            return Err("请选择完整的文件路径".into());
        }
        if matches!(request.task, Create | ExportCopy | SaveAs) && path.extension().is_none() {
            path.as_mut_os_string().push(".gp.toml");
        }
        match request.task {
            Open | Create => {
                if self.draft.dirty(self.deck) && !request.discard {
                    return Err("请先保存当前构筑，或确认放弃修改".into());
                }
                let (draft, deck) = if request.task == Open {
                    Draft::existing(path, &self.catalog)?
                } else {
                    (Draft::fresh(path)?, Deck::default())
                };
                self.draft = draft;
                self.deck = deck;
                self.current = 1;
                self.history = Default::default();
                self.message.clear();
            }
            ImportDeck => {
                let deck = if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"))
                {
                    let metadata = fs::metadata(&path).map_err(|e| e.to_string())?;
                    if !metadata.is_file()
                        || metadata.len() != 32768
                        || !(0..=1).contains(&request.file)
                    {
                        return Err(reason(exegp_compat::Error::Save));
                    }
                    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
                    let index = match request.deck {
                        0 => None,
                        1..=3 => Some((request.deck - 1) as u8),
                        _ => return Err(reason(exegp_compat::Error::Save)),
                    };
                    Deck::import_sram_deck(&self.catalog, &bytes, request.file as u8, index)
                        .map_err(reason)?
                } else {
                    Draft::existing(path, &self.catalog)?.1
                };
                self.change(deck);
                self.message = "已导入当前构筑，源文件未修改".into();
            }
            ExportCopy | SaveAs => {
                if self.draft.path.as_ref() == Some(&path) {
                    return Err("请为副本选择其他名称".into());
                }
                let mut copy = Draft::fresh(path)?;
                copy.save(self.deck)?;
                if request.task == SaveAs {
                    self.draft = copy;
                    self.message = "构筑已保存".into();
                } else {
                    self.message = format!("已导出副本  {}", copy.destination()?.display());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(task: FileTask, name: &str) -> FileRequest {
        FileRequest {
            task,
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    #[ignore = "requires SAITO_EXEGP_ROM"]
    fn first_save_adopts_only_a_new_destination() {
        use FileTask::*;
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy.gp.toml");
        let path = dir.path().join("active.gp.toml");
        let catalog =
            Catalog::read(&fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap())
                .unwrap();
        let mut session = Session::new(catalog, Draft::untitled(), Deck::default(), &[]);
        assert!(!session.draft.dirty(session.deck));
        session.place(1);
        let edited = session.deck;
        assert!(session.draft.dirty(edited));
        assert!(session.draft.save(edited).is_err());
        session
            .manage(request(ExportCopy, copy.to_str().unwrap()))
            .unwrap();
        let original = fs::read(&copy).unwrap();
        session.place(2);
        assert!(
            session
                .manage(request(SaveAs, copy.to_str().unwrap()))
                .is_err()
        );
        assert!(session.draft.path.is_none());
        assert!(session.draft.dirty(session.deck));
        assert_eq!(fs::read(&copy).unwrap(), original);
        session
            .manage(request(SaveAs, path.to_str().unwrap()))
            .unwrap();
        assert_eq!(session.draft.path.as_ref(), Some(&path));
        assert!(!session.draft.dirty(session.deck));
        let saved = session.deck;
        session.manage(request(Open, "copy.gp.toml")).unwrap();
        assert_eq!(session.deck, edited);
        session.manage(request(Open, "active.gp.toml")).unwrap();
        assert_eq!(session.deck, saved);
    }

    #[test]
    #[ignore = "local A89J and the disposable round-2 research save"]
    fn switch_import_and_export_preserve_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("active.gp.toml");
        let catalog =
            Catalog::read(&fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap())
                .unwrap();
        let mut draft = Draft::fresh(path.clone()).unwrap();
        let blank = Deck::default();
        draft.save(blank).unwrap();
        let original = fs::read(&path).unwrap();
        let save = fs::read(std::env::var_os("SAITO_EXEGP_TEST_SAVE").unwrap()).unwrap();
        let source = dir.path().join("fixture.sav");
        fs::write(&source, &save).unwrap();
        let mut session = Session::new(catalog, draft, blank, &[]);
        use FileTask::*;
        session.manage(request(ImportDeck, "fixture.sav")).unwrap();
        let imported = session.deck;
        assert_ne!(blank, imported);
        assert_eq!(session.history.past, [(blank, 1)]);
        assert!(session.manage(request(Create, "other")).is_err());
        assert!(session.manage(request(Open, "active.gp.toml")).is_err());
        assert!(session.manage(request(ExportCopy, "fixture.sav")).is_err());
        assert!(session.manage(request(ExportCopy, "active")).is_err());
        session.manage(request(ExportCopy, "副本")).unwrap();
        assert_eq!(session.draft.path.as_ref(), Some(&path));
        assert_eq!(session.draft.saved, Some(blank));
        assert_eq!(session.deck, imported);
        let mut create = request(Create, "other");
        create.discard = true;
        session.manage(create).unwrap();
        assert_eq!(session.deck, blank);
        assert!(session.history.past.is_empty());
        assert!(!session.draft.destination().unwrap().exists());
        assert!(session.manage(request(ExportCopy, "other")).is_err());
        session.manage(request(ImportDeck, "副本.gp.toml")).unwrap();
        assert_eq!(session.deck, imported);
        session.draft.save(session.deck).unwrap();
        session.manage(request(Open, "active.gp.toml")).unwrap();
        assert_eq!(session.deck, blank);
        assert!(session.manage(request(ExportCopy, "副本")).is_err());
        session.manage(request(Open, "副本.gp.toml")).unwrap();
        assert_eq!(session.deck, imported);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read(&source).unwrap(), save);
    }
}
