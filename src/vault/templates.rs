use super::*;
use crate::{lock, Shared};
use std::io::Write;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    name: String,
    layout: Value,
    show_frame: bool,
    show_sentence_trans: bool,
    show_vocab_notes: bool,
    show_source: bool,
}

impl Template {
    fn check(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 40
            || self.name.contains(char::is_control)
        {
            return Err("模板名称需为 1 至 40 个字符".into());
        }
        let valid_dimension = |v: &Value| v.as_u64().is_some_and(|n| (240..=4096).contains(&n));
        let data = &self.layout;
        if data["version"] != 1
            || !valid_dimension(&data["width"])
            || !valid_dimension(&data["height"])
            || !data["layers"]["quote"].is_object()
            || data.to_string().len() > 32 * 1024
        {
            return Err("无效的卡片模板，请检查图层和画幅".into());
        }
        Ok(())
    }

    fn apply(&self, options: &mut Value) {
        // Keep a complete copy with the note. Replacing or removing a preset
        // must not change the appearance of cards created using an older one.
        options["template"] = json!("custom");
        options["templateId"] = json!(self.id);
        options["layout"] = self.layout.clone();
        options["show_frame"] = json!(self.show_frame);
        options["show_sentence_trans"] = json!(self.show_sentence_trans);
        options["show_vocab_notes"] = json!(self.show_vocab_notes);
        options["show_source"] = json!(self.show_source);
    }
}
impl Vault {
    fn template_path(&self, id: &str) -> Result<PathBuf> {
        if !id
            .strip_prefix("card-")
            .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("无效的模板编号".into());
        }
        let folder = self.root.join("templates");
        if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("找不到模板目录".into());
        }
        Ok(folder.join(format!("{id}.json")))
    }
    fn read_template(&self, id: &str) -> Result<Template> {
        let file = self.template_path(id)?;
        let meta = file.symlink_metadata().map_err(err)?;
        if !meta.is_file() || meta.len() > 64 * 1024 {
            return Err("无效的卡片模板文件".into());
        }
        let saved: Template = serde_json::from_slice(&fs::read(file).map_err(err)?).map_err(err)?;
        if saved.id != id {
            return Err("模板编号与文件名不符".into());
        }
        saved.check()?;
        Ok(saved)
    }
    pub fn templates(&self) -> Vec<Template> {
        let mut list = Vec::new();
        if let Ok(files) = fs::read_dir(self.root.join("templates")) {
            for entry in files.flatten() {
                if let Some(id) = entry.file_name().to_string_lossy().strip_suffix(".json") {
                    if let Ok(template) = self.read_template(id) {
                        list.push(template);
                    }
                }
            }
        }
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }
    pub(super) fn resolve_template(&self, options: &mut Value) {
        if let Some(id) = options["template"]
            .as_str()
            .filter(|s| s.starts_with("card-"))
        {
            if let Ok(template) = self.read_template(id) {
                template.apply(options);
            } else {
                // A missing file must never prevent capturing a video note.
                options["template"] = json!("paper");
            }
        }
    }
    fn save_template(&self, mut data: Template) -> Result<Template> {
        data.name = data.name.trim().to_owned();
        data.check()?;
        if self
            .templates()
            .iter()
            .any(|t| t.id != data.id && t.name == data.name)
        {
            return Err("同名模板已存在，请换一个名称".into());
        }
        let new = data.id.is_empty();
        if new {
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(err)?;
            data.id = format!("card-{:032x}", u128::from_le_bytes(bytes));
        } else {
            self.read_template(&data.id)?;
        }
        let path = self.template_path(&data.id)?;
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(err)?;
        tmp.write_all(&serde_json::to_vec_pretty(&data).map_err(err)?)
            .map_err(err)?;
        if new {
            tmp.persist_noclobber(&path)
        } else {
            tmp.persist(&path)
        }
        .map_err(err)?;
        Ok(data)
    }
    fn delete_template(&self, id: &str) -> Result<()> {
        if self.config.template == id {
            return Err("请先在「笔记与学习 → 默认卡片」选择其它模板".into());
        }
        self.read_template(id)?;
        fs::remove_file(self.template_path(id)?).map_err(err)
    }
}

#[tauri::command]
pub fn save_template(state: Shared, root: PathBuf, template: Template) -> Result<Template> {
    let db = state.vault()?;
    let v = lock(&db)?;
    if v.root != root {
        return Err("笔记目录已切换".into());
    }
    v.save_template(template)
}
#[tauri::command]
pub fn delete_template(state: Shared, root: PathBuf, id: String) -> Result<()> {
    let db = state.vault()?;
    let v = lock(&db)?;
    if v.root != root {
        return Err("笔记目录已切换".into());
    }
    v.delete_template(&id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_are_local_and_notes_keep_their_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = Vault::open(tmp.path().to_owned()).unwrap();
        let template = Template {
            id: String::new(),
            name: "测试模板".into(),
            show_frame: true,
            show_sentence_trans: true,
            show_vocab_notes: false,
            show_source: true,
            layout: json!({"version":1,"width":1080,"height":1920,"layers":{"quote":{"size":64}}}),
        };
        let mut saved = db.save_template(template.clone()).unwrap();
        assert!(db.save_template(template).is_err());
        assert_eq!(db.templates().len(), 1);
        let note = Note {
            meta: Meta {
                id: "n".into(),
                card_options: json!({"template":saved.id}),
                ..Default::default()
            },
            ..Default::default()
        };
        db.save(note).unwrap();
        saved.layout["width"] = json!(1200);
        db.save_template(saved.clone()).unwrap();
        db.config.template = saved.id.clone();
        assert!(db.delete_template(&saved.id).is_err());
        db.config.template = "paper".into();
        db.delete_template(&saved.id).unwrap();
        db.rebuild().unwrap();
        let n = db.read("n").unwrap();
        assert_eq!(n.meta.card_options["layout"]["width"], 1080);
        assert_eq!(n.meta.card_options["template"], "custom");
        assert!(db.template_path("card-../config").is_err());
        assert!(db.templates().is_empty());
        let mut missing = json!({"template":saved.id});
        db.resolve_template(&mut missing);
        assert_eq!(missing["template"], "paper");
        saved.layout["height"] = json!(10000000000u64);
        assert!(saved.check().is_err());
    }
}
