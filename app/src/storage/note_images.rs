//! 记事本里的图：每张一条记录，自己记着钉在第几行、偏多少、多宽，不写进正文
//! 文件单独放在 `note_images/`：早先的版本启动时会清掉 `images/` 里它不认识的文件，混在一起会被误删

use super::*;
use crate::models::{NoteImage, NoteImagePlace};

const DIR: &str = "note_images";

pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS note_images (
        id         TEXT PRIMARY KEY,
        note_id    TEXT NOT NULL,
        file_name  TEXT NOT NULL,
        name       TEXT NOT NULL DEFAULT '',
        mime       TEXT NOT NULL DEFAULT '',
        pic_w      INTEGER NOT NULL DEFAULT 0,
        pic_h      INTEGER NOT NULL DEFAULT 0,
        line       INTEGER NOT NULL DEFAULT 0,
        x          REAL NOT NULL DEFAULT 0,
        dy         REAL NOT NULL DEFAULT 0,
        width      REAL NOT NULL DEFAULT 0,
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        deleted_at TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX IF NOT EXISTS idx_note_images_note ON note_images (note_id);
";

pub(super) fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR)
}

/// 写进 Markdown 链接里的地址：空格、括号、中文都转义，哪个编辑器都认
fn file_url(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/:-_.~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

/// 改一页的图：列出来的按给的位置放好，没列出来的算删了（撤销时再列出来就回来）
pub(super) fn place(conn: &Connection, note_id: &str, places: &[NoteImagePlace]) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE note_images SET deleted_at = ?1 WHERE note_id = ?2 AND deleted_at = ''",
        params![now_local_str(), note_id],
    )?;
    let mut put = conn.prepare(
        "UPDATE note_images SET line = ?1, x = ?2, dy = ?3, width = ?4, pic_w = ?5, pic_h = ?6,
         sort_order = ?7, deleted_at = '' WHERE id = ?8 AND note_id = ?9",
    )?;
    for (order, p) in places.iter().enumerate() {
        put.execute(params![p.line, p.x, p.dy, p.width, p.pic_w, p.pic_h, order as i64, p.id, note_id])?;
    }
    Ok(())
}

impl TodoStorage {
    pub(super) fn note_images_dir(&self) -> PathBuf {
        dir_in(&self.data_dir)
    }

    pub(super) fn images_of_note(&self, note_id: &str) -> rusqlite::Result<Vec<NoteImage>> {
        let dir = self.note_images_dir();
        let mut stmt = self.conn.prepare(
            "SELECT id, file_name, name, mime, pic_w, pic_h, line, x, dy, width
             FROM note_images WHERE note_id = ?1 AND deleted_at = '' ORDER BY sort_order, created_at",
        )?;
        let rows = stmt.query_map(params![note_id], |row| {
            let file_name: String = row.get(1)?;
            Ok(NoteImage {
                id: row.get(0)?,
                url: file_url(&dir.join(&file_name)),
                file_name,
                name: row.get(2)?,
                mime: row.get(3)?,
                pic_w: row.get(4)?,
                pic_h: row.get(5)?,
                line: row.get(6)?,
                x: row.get(7)?,
                dy: row.get(8)?,
                width: row.get(9)?,
            })
        })?;
        rows.collect()
    }

    /// 先记成删掉的：等这一页保存时说了摆在哪儿才算数，没摆成的下次启动清走
    fn insert_note_image(&self, note_id: &str, image: &NoteImage) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO note_images (id, note_id, file_name, name, mime, pic_w, pic_h, created_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    image.id, note_id, image.file_name, image.name, image.mime, image.pic_w, image.pic_h,
                    now_local_str()
                ],
            )
            .map_err(|e| format!("保存图片失败: {}", e))?;
        Ok(())
    }

    /// 把一张图存进这一页；放在哪儿由随后保存这一页时告诉（见 `update_tag_note`）
    pub fn add_note_image(&self, note_id: &str, input: &PendingAttachmentInput) -> Result<NoteImage, String> {
        let dir = self.note_images_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("无法创建图片目录: {}", e))?;
        let id = new_id("img");
        let file_name = format!("{}.{}", id, ext_from_name_or_mime(&input.name, &input.mime));
        let path = dir.join(&file_name);
        let (mime, _) = write_attachment(input, &path)?;
        let image = NoteImage {
            id,
            url: file_url(&path),
            file_name,
            name: input.name.trim().to_string(),
            mime,
            ..NoteImage::default()
        };
        self.insert_note_image(note_id, &image)?;
        Ok(image)
    }

    /// 剪下来又贴回记事本的图：文件还在，就给这一页再记一条，不另存一份
    pub fn adopt_note_image(&self, note_id: &str, file_name: &str) -> Result<Option<NoteImage>, String> {
        let Ok(path) = self.attachment_path("note-image", file_name) else {
            return Ok(None);
        };
        let found = self
            .conn
            .query_row(
                "SELECT name, mime, pic_w, pic_h, width FROM note_images WHERE file_name = ?1 LIMIT 1",
                params![file_name],
                |row| {
                    Ok(NoteImage {
                        id: new_id("img"),
                        file_name: file_name.to_string(),
                        url: file_url(&path),
                        name: row.get(0)?,
                        mime: row.get(1)?,
                        pic_w: row.get(2)?,
                        pic_h: row.get(3)?,
                        width: row.get(4)?,
                        ..NoteImage::default()
                    })
                },
            )
            .ok();
        if let Some(image) = &found {
            self.insert_note_image(note_id, image)?;
        }
        Ok(found)
    }

    /// 启动时清一次：上回删掉、已经撤销不回来的图，记录和文件都收走
    pub(super) fn sweep_note_images(&self) {
        let _ = self.conn.execute("DELETE FROM note_images WHERE deleted_at <> ''", []);
        let known: rusqlite::Result<HashSet<String>> = self
            .conn
            .prepare("SELECT file_name FROM note_images")
            .and_then(|mut stmt| stmt.query_map([], |row| row.get(0))?.collect());
        // 没读出名单就一个也别删
        let (Ok(known), Ok(entries)) = (known, fs::read_dir(self.note_images_dir())) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_str().is_some_and(|n| known.contains(n)) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// 换存储目录时，记录和文件一起搬过去
    pub(super) fn copy_note_images(&self, to: &Connection, target_dir: &Path) -> Result<(), String> {
        let (from_dir, to_dir) = (self.note_images_dir(), dir_in(target_dir));
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM note_images")
            .map_err(|e| e.to_string())?;
        let columns = stmt.column_names().join(", ");
        let n = stmt.column_count();
        let marks = (1..=n).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
        let insert = format!("INSERT OR REPLACE INTO note_images ({columns}) VALUES ({marks})");
        let rows = stmt
            .query_map([], |row| {
                let values = (0..n).map(|i| row.get(i)).collect::<rusqlite::Result<Vec<rusqlite::types::Value>>>()?;
                Ok((row.get::<_, String>("file_name")?, values))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (file_name, values) = row.map_err(|e| e.to_string())?;
            fs::create_dir_all(&to_dir).map_err(|e| format!("无法创建图片目录: {}", e))?;
            let (src, dst) = (from_dir.join(&file_name), to_dir.join(&file_name));
            if src.exists() && !dst.exists() {
                fs::copy(&src, &dst).map_err(|e| format!("复制记事本图片失败: {}", e))?;
            }
            to.execute(&insert, rusqlite::params_from_iter(values))
                .map_err(|e| format!("迁移记事本图片失败: {}", e))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage_in(root: &Path) -> TodoStorage {
        let (images_dir, files_dir, drafts_dir) = ensure_subfolders(root).unwrap();
        let db_file = root.join(DB_FILENAME);
        TodoStorage {
            bootstrap_file: root.join("bootstrap.json"),
            data_dir: root.to_path_buf(),
            conn: open_and_init_db(&db_file).unwrap(),
            db_file,
            images_dir,
            files_dir,
            drafts_dir,
            state: AppStateData {
                items: Vec::new(),
                daily_logs: Vec::new(),
                settings: AppSettings::default(),
            },
            undo_stack: VecDeque::new(),
            last_backup_dir: None,
        }
    }

    fn png(name: &str) -> PendingAttachmentInput {
        PendingAttachmentInput {
            kind: "image".to_string(),
            name: name.to_string(),
            mime: "image/png".to_string(),
            source_path: None,
            data_url: Some(format!("data:image/png;base64,{}", BASE64.encode(b"PNGDATA"))),
        }
    }

    fn at(id: &str, line: i64) -> NoteImagePlace {
        NoteImagePlace { id: id.to_string(), pic_w: 640, pic_h: 480, line, x: 12.0, dy: 4.5, width: 180.0 }
    }

    #[test]
    fn note_images_follow_their_page() {
        let root = std::env::temp_dir().join(format!("todot note 图 {}", new_id("dir")));
        let s = storage_in(&root);
        let page = s.get_tag_notes().unwrap().active_id;
        let a = s.add_note_image(&page, &png("河滩 (1).png")).unwrap();
        let b = s.add_note_image(&page, &png("b.png")).unwrap();
        assert!(a.url.starts_with("file:///") && a.url.ends_with(".png"));
        assert!(!a.url.contains([' ', '(', '图']));

        // 还没说摆在哪儿的不算
        assert!(s.get_tag_note_by_id(&page).unwrap().images.is_empty());

        // 正文和图一起存，顺序和位置都记得
        s.update_tag_note(&page, "一\n二".to_string(), Some(vec![at(&b.id, 1), at(&a.id, 0)])).unwrap();
        let note = s.get_tag_note_by_id(&page).unwrap();
        assert_eq!(note.content, "一\n二");
        let got: Vec<_> = note.images.iter().map(|i| (i.id.as_str(), i.line, i.x, i.dy, i.width)).collect();
        assert_eq!(got, [(b.id.as_str(), 1, 12.0, 4.5, 180.0), (a.id.as_str(), 0, 12.0, 4.5, 180.0)]);

        // 没列出来的算删了，撤销时再列出来就回来；只存正文的时候不动图
        s.update_tag_note(&page, "一".to_string(), Some(vec![at(&b.id, 0)])).unwrap();
        assert_eq!(s.get_tag_note_by_id(&page).unwrap().images.len(), 1);
        s.update_tag_note(&page, "一".to_string(), Some(vec![at(&a.id, 0), at(&b.id, 0)])).unwrap();
        s.update_tag_note(&page, "二".to_string(), None).unwrap();
        assert_eq!(s.get_tag_note_by_id(&page).unwrap().images.len(), 2);

        // 整页删了再恢复，图还在；清扫也不碰它
        s.create_tag_note("另一页".to_string()).unwrap();
        s.delete_tag_note(&page).unwrap();
        s.sweep_note_images();
        let back = s.restore_tag_note(&page).unwrap();
        assert_eq!(back.notes.iter().find(|n| n.id == page).unwrap().images.len(), 2);
        assert!(s.attachment_path("note-image", &a.file_name).is_ok());

        // 贴到别的页：共用一个文件，原来那条删了、扫过了，文件也还在
        let other = back.notes.iter().find(|n| n.id != page).unwrap().id.clone();
        let copy = s.adopt_note_image(&other, &a.file_name).unwrap().unwrap();
        assert_eq!((copy.pic_w, copy.pic_h, copy.name.as_str()), (640, 480, "河滩 (1).png"));
        assert!(s.adopt_note_image(&other, "../todot.db").unwrap().is_none());
        assert!(s.adopt_note_image(&other, "img_nope.png").unwrap().is_none());
        s.update_tag_note(&other, String::new(), Some(vec![at(&copy.id, 0)])).unwrap();
        s.update_tag_note(&page, String::new(), Some(Vec::new())).unwrap();
        s.sweep_note_images();
        assert!(s.attachment_path("note-image", &a.file_name).is_ok());
        assert!(s.attachment_path("note-image", &b.file_name).is_err());
        drop(s);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn note_images_survive_backup_and_moving_house() {
        let root = std::env::temp_dir().join(format!("todot_nimg_{}", new_id("dir")));
        let mut s = storage_in(&root.join("a"));
        let page = s.get_tag_notes().unwrap().active_id;
        let img = s.add_note_image(&page, &png("a.png")).unwrap();
        s.update_tag_note(&page, "字".to_string(), Some(vec![at(&img.id, 0)])).unwrap();

        let backup = PathBuf::from(s.backup_data_dir(&root.join("bk")).unwrap().backup_dir);
        assert_eq!(fs::read(dir_in(&backup).join(&img.file_name)).unwrap(), b"PNGDATA");
        assert_eq!(s.get_storage_info().image_count, 1);

        let new_home = root.join("b");
        s.switch_data_dir(&new_home.display().to_string()).unwrap();
        let moved = s.get_tag_note_by_id(&page).unwrap().images;
        assert_eq!((moved.len(), moved[0].x, moved[0].pic_w), (1, 12.0, 640));
        assert_eq!(fs::read(dir_in(&new_home).join(&img.file_name)).unwrap(), b"PNGDATA");
        drop(s);
        fs::remove_dir_all(&root).unwrap();
    }
}
