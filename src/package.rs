//! Самостоятельная сборка игры.
//!
//! Собранная игра — это копия исполняемого файла движка, к которой в конец
//! дописан проект (JSON) и трейлер с меткой. При запуске движок проверяет
//! свой файл: если трейлер есть, он играет встроенный проект и не требует
//! ни редактора, ни файлов рядом.
//!
//! Формат трейлера в конце файла: [JSON][длина u64 LE][метка 8 байт].

const MAGIC: &[u8; 8] = b"UWPAYLD1";
const TRAILER_LEN: usize = 16;

/// Собирает бинарный образ игры: исходный exe + проект.
pub fn embed(engine_exe: &[u8], project_json: &str) -> Vec<u8> {
    // Если к исходнику уже что-то приклеено, отрезаем старый проект.
    let base = strip(engine_exe);
    let mut out = Vec::with_capacity(base.len() + project_json.len() + TRAILER_LEN);
    out.extend_from_slice(base);
    out.extend_from_slice(project_json.as_bytes());
    out.extend_from_slice(&(project_json.len() as u64).to_le_bytes());
    out.extend_from_slice(MAGIC);
    out
}

/// Возвращает встроенный проект, если образ собран через `embed`.
pub fn extract(image: &[u8]) -> Option<&str> {
    if image.len() < TRAILER_LEN {
        return None;
    }
    let tail = &image[image.len() - TRAILER_LEN..];
    if &tail[8..] != MAGIC {
        return None;
    }
    let len = u64::from_le_bytes(tail[..8].try_into().ok()?) as usize;
    let end = image.len() - TRAILER_LEN;
    if len > end {
        return None;
    }
    std::str::from_utf8(&image[end - len..end]).ok()
}

/// Исходный образ без встроенного проекта.
fn strip(image: &[u8]) -> &[u8] {
    if image.len() < TRAILER_LEN || &image[image.len() - 8..] != MAGIC {
        return image;
    }
    let len = u64::from_le_bytes(image[image.len() - TRAILER_LEN..image.len() - 8].try_into().unwrap()) as usize;
    let cut = image.len() - TRAILER_LEN;
    if len > cut {
        return image;
    }
    &image[..cut - len]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embed_then_extract_roundtrip() {
        let exe = b"fake-engine-binary".to_vec();
        let img = embed(&exe, "{\"name\":\"x\"}");
        assert_eq!(extract(&img), Some("{\"name\":\"x\"}"));
    }

    #[test]
    fn plain_binary_has_no_project() {
        assert_eq!(extract(b"just bytes"), None);
    }

    #[test]
    fn re_embedding_replaces_old_project() {
        let exe = b"engine".to_vec();
        let first = embed(&exe, "first-project");
        let second = embed(&first, "second");
        assert_eq!(extract(&second), Some("second"));
        assert_eq!(second.len(), exe.len() + "second".len() + TRAILER_LEN);
    }
}
