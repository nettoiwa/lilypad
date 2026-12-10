use crate::document::{Atom, Block, Document, LineBreak, Link, Picture, BOLD, CELL, ITALIC, RULE, STRIKE};
use std::{path::{Path, PathBuf}, sync::Arc};

impl Picture {
    pub fn local_path(&self, base: &Path) -> Option<PathBuf> {
        if self.path.starts_with("//") || self.path.starts_with("\\\\") || self.path.contains("://") {
            return None;
        }
        let name = self.path.replace("%20", " ").replace("%28", "(")
            .replace("%29", ")").replace("%3E", ">");
        if name.contains(':') && (!cfg!(windows) || name.as_bytes().get(1) != Some(&b':')) {
            return None;
        }
        Some(base.join(name))
    }
}

fn escaped_at(s: &str, index: usize) -> bool {
    s.as_bytes()[..index].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

pub fn reference(s: &str) -> Option<(&str, &str, usize)> {
    let s = s.strip_prefix('[')?;
    let end = s.match_indices("](").find(|(i, _)| !escaped_at(s, *i))?.0;
    let target = &s[end + 2..];
    let mut depth = 1;
    let mut angle = target.starts_with('<');
    let mut title = false;
    for (i, ch) in target.char_indices() {
        if escaped_at(target, i) { continue; }
        match ch {
            '>' if angle => angle = false,
            '"' if !angle => title = !title,
            '(' if !angle && !title => depth += 1,
            ')' if !angle && !title => {
                depth -= 1;
                if depth == 0 { return Some((&s[..end], &target[..i], end + i + 4)); }
            }
            _ => {}
        }
    }
    None
}

fn split_target(target: &str) -> (String, Option<String>) {
    let target = target.trim();
    let (path, title) = target.strip_prefix('<').and_then(|s| s.split_once('>'))
        .or_else(|| target.split_once(" \"")).unwrap_or((target, ""));
    let title = title.trim().trim_matches('"');
    (unescape(path), (!title.is_empty()).then(|| unescape(title)))
}

pub fn picture(alt: &str, target: &str) -> Picture {
    let (path, mut title) = split_target(target);
    let width = title.as_deref().and_then(|title| {
        let (original, width) = title.rsplit_once(" | lilypad-width=")
            .or_else(|| title.strip_prefix("lilypad-width=").map(|width| ("", width)))?;
        Some(((!original.is_empty()).then(|| original.to_owned()), width.parse::<u32>().ok()?.clamp(1, 8192)))
    });
    let width = width.map(|(original, width)| { title = original; width });
    Picture { alt: unescape(alt), path, title, width }
}

fn unescape(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        out.push(if ch == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            chars.next().unwrap()
        } else { ch });
    }
    out
}

fn inline(out: &mut Vec<Atom>, mut text: &str, block: Block, style: u8, link: Option<&Arc<Link>>, depth: u8) {
    while !text.is_empty() {
        if let Some(after) = text.strip_prefix('\\') &&
            let Some(ch) = after.chars().next().filter(char::is_ascii_punctuation)
        {
            out.push(Atom { style, link: link.cloned(), ..Atom::new(ch, block) });
            text = &after[ch.len_utf8()..];
            continue;
        }
        if let Some((alt, target, used)) = text.strip_prefix('!').and_then(reference) {
            out.push(Atom::image(picture(alt, target), block));
            text = &text[used + 1..];
            continue;
        }
        if depth < 16 && link.is_none() && let Some((label, target, used)) = reference(text) {
            let (target, title) = split_target(target);
            let link = Arc::new(Link { target, title });
            inline(out, label, block, style, Some(&link), depth + 1);
            text = &text[used..];
            continue;
        }
        let delimiters = [
            ("***", BOLD | ITALIC), ("___", BOLD | ITALIC), ("**", BOLD), ("__", BOLD),
            ("~~", STRIKE), ("*", ITALIC), ("_", ITALIC),
        ];
        let span = (depth < 16).then(|| delimiters.into_iter().find_map(|(delimiter, mark)| {
            let rest = text.strip_prefix(delimiter)?;
            if rest.starts_with(char::is_whitespace) { return None; }
            let (mut end, _) = rest.match_indices(delimiter).find(|(i, _)| *i > 0 &&
                !escaped_at(rest, *i) && !rest[..*i].ends_with(char::is_whitespace))?;
            // In a bold run that ends with an italic run, the final three stars
            // close the italic delimiter first.
            if delimiter == "**" && rest[end..].starts_with("***") && rest[..end].contains('*') { end += 1; }
            Some((rest, end, delimiter.len(), mark))
        })).flatten();
        if let Some((rest, end, len, mark)) = span {
            inline(out, &rest[..end], block, style | mark, link, depth + 1);
            text = &rest[end + len..];
        } else {
            let ch = text.chars().next().unwrap();
            out.push(Atom { style, link: link.cloned(), ..Atom::new(ch, block) });
            text = &text[ch.len_utf8()..];
        }
    }
}

fn cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let line = line.strip_suffix('|').filter(|_| !escaped_at(line, line.len() - 1)).unwrap_or(line);
    let mut start = 0;
    let mut cells = Vec::new();
    for (index, _) in line.match_indices('|').filter(|(index, _)| !escaped_at(line, *index)) {
        cells.push(line[start..index].trim());
        start = index + 1;
    }
    cells.push(line[start..].trim());
    cells
}

fn table_separator(line: &str) -> bool {
    line.contains('|') && cells(line).iter().all(|cell| {
        let cell = cell.trim_matches(':');
        cell.len() >= 3 && cell.bytes().all(|b| b == b'-')
    })
}

pub fn block_prefix(line: &str) -> (Block, &str) {
    let trimmed = line.trim_start();
    let heading = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&heading) && let Some(text) = trimmed[heading..].strip_prefix(' ') {
        let text = text.trim_end();
        let closing = text.trim_end_matches('#');
        return (Block::Heading(heading as u8), if closing.ends_with(' ') { closing.trim_end() } else { text });
    }
    let mut marks = trimmed.chars().filter(|ch| !ch.is_whitespace());
    if let Some(first) = marks.next() && matches!(first, '-' | '_' | '*') &&
        marks.clone().count() >= 2 && marks.all(|ch| ch == first)
    {
        return (Block::Rule, "");
    }
    if let Some(quote) = trimmed.strip_prefix('>') {
        return (Block::Quote, quote.strip_prefix(' ').unwrap_or(quote));
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(marker) { return (Block::Bullet, rest); }
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) &&
        let Some(rest) = trimmed[digits..].strip_prefix(". ").or_else(|| trimmed[digits..].strip_prefix(") "))
    {
        return (Block::Number(trimmed[..digits].parse().unwrap_or(1)), rest);
    }
    (Block::Paragraph, line)
}

pub fn parse(source: &str) -> Document {
    let normalized = source.strip_prefix('\u{feff}').unwrap_or(source).replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.split('\n').peekable();
    let mut doc = Document::default();
    let mut columns = 0;
    let mut fence = None;
    while let Some(line) = lines.next() {
        let previous_break = doc.atoms.last().filter(|atom| atom.ch == '\n').map(|atom| (atom.line_break, atom.block));
        let mut line_break = LineBreak::Soft;
        let trimmed = line.trim_start();
        let run = trimmed.chars().next().filter(|ch| matches!(ch, '\u{60}' | '~'))
            .map(|ch| (ch, trimmed.chars().take_while(|c| *c == ch).count()))
            .filter(|(_, count)| *count >= 3);
        let block = if fence.is_some() || run.is_some() {
            if fence.is_none() { fence = run; }
            else if let (Some((expected, length)), Some((actual, count))) = (fence, run) &&
                expected == actual && count >= length && trimmed[count..].trim().is_empty()
            { fence = None; }
            doc.atoms.extend(line.chars().map(|ch| Atom::new(ch, Block::Literal)));
            Block::Literal
        } else if line.contains('|') && lines.peek().is_some_and(|line| table_separator(line)) {
            let cells = cells(line);
            columns = cells.len();
            lines.next();
            parse_cells(&mut doc, cells, Block::TableHead);
            Block::TableHead
        } else if columns > 0 && line.contains('|') {
            let mut cells = cells(line);
            cells.resize(columns, "");
            parse_cells(&mut doc, cells, Block::TableRow);
            Block::TableRow
        } else {
            columns = 0;
            let continuation = previous_break.and_then(|(kind, block)| {
                if kind != LineBreak::Hard { return None; }
                if line.is_empty() { return Some((block, line)); }
                let indent = list_indent(block)?;
                Some((block, line.strip_prefix(" ".repeat(indent).as_str())?))
            });
            let (block, mut body) = continuation.unwrap_or_else(|| block_prefix(line));
            if matches!(block, Block::Paragraph | Block::Quote | Block::Bullet | Block::Number(_)) &&
                lines.peek().is_some()
            {
                if body.ends_with('\\') && !escaped_at(body, body.len() - 1) &&
                    lines.peek().is_some_and(|next| !next.trim().is_empty())
                {
                    body = &body[..body.len() - 1];
                    line_break = LineBreak::Hard;
                } else if body.ends_with("  ") {
                    body = body.trim_end_matches(' ');
                    line_break = LineBreak::Hard;
                }
            }
            if block == Block::Rule { doc.atoms.push(Atom::new(RULE, block)); }
            else { inline(&mut doc.atoms, body, block, 0, None, 0); }
            block
        };
        let last_table_row = block.table() && lines.peek().is_none();
        if lines.peek().is_some() || last_table_row {
            if line_break != LineBreak::Hard && block != Block::Literal && !line.trim().is_empty() &&
                lines.peek() == Some(&"") && lines.clone().nth(1).is_some()
            {
                lines.next();
                line_break = LineBreak::Paragraph;
            }
            doc.atoms.push(Atom::newline(block, line_break));
        }
        doc.tail = if last_table_row { Block::Paragraph } else { block };
    }
    doc
}

fn list_indent(block: Block) -> Option<usize> {
    match block {
        Block::Bullet => Some(2),
        Block::Number(number) => Some(number.to_string().len() + 2),
        _ => None,
    }
}

fn parse_cells(doc: &mut Document, cells: Vec<&str>, block: Block) {
    for (index, cell) in cells.into_iter().enumerate() {
        if index > 0 { doc.atoms.push(Atom::new(CELL, block)); }
        inline(&mut doc.atoms, cell, block, 0, None, 0);
    }
}

fn escape(out: &mut String, ch: char) {
    if matches!(ch, '\\' | '*' | '_' | '~' | '|' | '[' | ']' | '<' | '>' | '\u{60}') { out.push('\\'); }
    out.push(ch);
}

fn target(out: &mut String, path: &str, title: Option<&str>) {
    out.push_str("(<");
    out.push_str(&path.replace('>', "%3E").replace('<', "%3C").replace('\n', "%0A"));
    out.push('>');
    if let Some(title) = title {
        out.push_str(" \"");
        out.push_str(&title.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " "));
        out.push('"');
    }
    out.push(')');
}

fn delimiters(out: &mut String, from: u8, to: u8) {
    let marks = [(BOLD, "**"), (ITALIC, "_"), (STRIKE, "~~")];
    let difference = from ^ to;
    if difference == 0 { return; }
    let boundary = difference.trailing_zeros();
    for (bit, marker) in marks.into_iter().rev() {
        if bit.trailing_zeros() >= boundary && from & bit != 0 { out.push_str(marker); }
    }
    for (bit, marker) in marks {
        if bit.trailing_zeros() >= boundary && to & bit != 0 { out.push_str(marker); }
    }
}

fn write_inline(out: &mut String, atoms: &[Atom]) {
    let mut style = 0;
    let mut link: Option<&Link> = None;
    for (i, atom) in atoms.iter().enumerate() {
        let mut next = atom.link.as_deref();
        if atom.picture.is_some() { next = None; }
        if link != next {
            delimiters(out, style, 0);
            style = 0;
            if let Some(link) = link {
                out.push(']');
                target(out, &link.target, link.title.as_deref());
            }
            if next.is_some() { out.push('['); }
            link = next;
        }
        if let Some(picture) = &atom.picture {
            delimiters(out, style, 0);
            style = 0;
            out.push_str("![");
            for ch in picture.alt.chars() { escape(out, ch); }
            out.push(']');
            let size = picture.width.map(|width| match &picture.title {
                Some(title) => format!("{title} | lilypad-width={width}"),
                None => format!("lilypad-width={width}"),
            });
            target(out, &picture.path, size.as_deref().or(picture.title.as_deref()));
        } else if atom.ch.is_whitespace() {
            let following = atoms.get(i + 1).map_or(0, |atom| atom.style);
            let next_style = style & following & atom.style;
            delimiters(out, style, next_style);
            style = next_style;
            escape(out, atom.ch);
        } else {
            delimiters(out, style, atom.style);
            style = atom.style;
            escape(out, atom.ch);
        }
    }
    delimiters(out, style, 0);
    if let Some(link) = link {
        out.push(']');
        target(out, &link.target, link.title.as_deref());
    }
}

pub fn write(doc: &Document) -> String {
    let mut out = String::new();
    let mut offset = 0;
    let mut previous = Block::Paragraph;
    while offset < doc.len() {
        let end = doc.end(offset);
        let block = doc.block(offset);
        let atoms = &doc.atoms[offset..end];
        if offset > 0 && previous != block && (block == Block::TableHead || previous.table() && !block.table()) &&
            !out.ends_with("\n\n") && !atoms.is_empty()
        { out.push('\n'); }
        let continuation = offset.checked_sub(1).and_then(|i| doc.atoms.get(i))
            .is_some_and(|atom| atom.line_break == LineBreak::Hard && atom.block == block);
        if let Some(indent) = list_indent(block).filter(|_| continuation) {
            out.push_str(&" ".repeat(indent));
        } else { match block {
            Block::Heading(level) => { out.push_str(&"#".repeat(usize::from(level))); out.push(' '); }
            Block::Quote => out.push_str("> "),
            Block::Bullet => out.push_str("- "),
            Block::Number(number) => { out.push_str(&number.to_string()); out.push_str(". "); }
            _ => {}
        } }
        match block {
            Block::Rule => out.push_str("---"),
            Block::Literal => out.extend(atoms.iter().map(|atom| atom.ch)),
            Block::TableHead | Block::TableRow => {
                let columns = atoms.split(|atom| atom.ch == CELL);
                let mut count = 0;
                out.push('|');
                for cell in columns {
                    out.push(' ');
                    write_inline(&mut out, cell);
                    out.push_str(" |");
                    count += 1;
                }
                if block == Block::TableHead {
                    out.push_str("\n|");
                    for _ in 0..count { out.push_str(" --- |"); }
                }
            }
            _ => {
                if block == Block::Paragraph {
                    let plain: String = atoms.iter().map(|atom| atom.ch).collect();
                    match block_prefix(&plain).0 {
                        Block::Heading(_) | Block::Bullet | Block::Quote => out.push('\\'),
                        _ => {}
                    }
                }
                write_inline(&mut out, atoms);
            }
        }
        if let Some(atom) = doc.atoms.get(end) {
            if atom.line_break == LineBreak::Hard {
                if doc.atoms.get(end + 1).is_some_and(|next| next.ch != '\n') { out.push('\\'); }
                else { out.push_str("  "); }
            }
            out.push('\n');
            if atom.line_break == LineBreak::Paragraph { out.push('\n'); }
        }
        previous = block;
        offset = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_images_links_and_tables_survive_an_edit_and_reopen() {
        let input = concat!(
            "# Сцена 5\n\n",
            "Интерьер **церкви _ночью_**. ~~Удалить~~ [Ссылка](<https://example.com/a(b)>).\n\n",
            "![Рисунок](<_assets/ночь.png> \"lilypad-width=360\")\n\n",
            "> Реплика\n\n- Один\n- Два\n\n1. Первый\n2. Второй\n\n",
            "| Имя | Реплика |\n| --- | --- |\n| Джей | Да \\| Нет |\n\n---\n",
        );
        let mut document = parse(input);
        document.replace(3..3, "🌿", None);
        let saved = write(&document);
        assert!(saved.contains("**церкви _ночью_**"), "{saved}");
        assert!(saved.contains("Да \\| Нет"), "{saved}");
        assert_eq!(parse(&saved), document);
    }

    #[test]
    fn image_resize_undo_redo_and_utf8_indices() {
        use crate::document::{History, Selection};
        let mut document = parse("Этаж 🌿\n\nПосле");
        let before = document.clone();
        let cursor = Selection::caret(6);
        let mut history = History::default();
        let next = document.insert_picture(cursor.range(), Picture {
            alt: "Лист".into(), path: "_assets/leaf.png".into(), width: Some(200), title: None,
        });
        history.record(before.clone(), cursor);
        let with_picture = document.clone();
        assert!(write(&document).contains("![Лист](<_assets/leaf.png> \"lilypad-width=200\")"));
        assert_eq!(history.step(&mut document, Selection::caret(next), false), Some(cursor));
        assert_eq!(document, before);
        assert_eq!(history.step(&mut document, cursor, true), Some(Selection::caret(next)));
        assert_eq!(document, with_picture);
    }

    #[test]
    fn an_enter_after_text_creates_a_markdown_paragraph() {
        let mut document = parse("Один");
        let end = document.len();
        assert_eq!(document.replace(end..end, "\u{2029}", None), 1);
        assert_eq!(document.text(), "Один\n");
        let end = document.len();
        document.replace(end..end, "Два", None);
        assert_eq!(write(&document), "Один\n\nДва");
        assert_eq!(parse(&write(&document)), document);
    }

    #[test]
    fn line_breaks_round_trip_and_backspace_merges_the_surrounding_text() {
        for original in ["**Привет** 🌿", "- Первый", "3. Первый", "> Реплика"] {
            let mut document = parse(original);
            let end = document.len();
            assert_eq!(document.replace(end..end, "\u{2028}", None), 1);
            assert_eq!(document.replace(end+1..end+1, "дальше", None), 6);
            let saved = write(&document);
            assert!(saved.contains("\\\n"), "{saved}");
            assert_eq!(parse(&saved), document);
            document.replace(end..end + 1, "", None);
            assert!(!document.text().contains('\n'));
            assert!(document.text().ends_with("дальше"));
        }
        let doc = parse("А\n\n\n\nБ");
        assert_eq!(doc.text(), "А\n\n\nБ");
        assert_eq!(write(&doc), "А\n\n\n\nБ");
        let mut trailing = parse("Один");
        let end = trailing.len();
        trailing.replace(end..end, "\u{2028}\u{2028}", None);
        assert_eq!(parse(&write(&trailing)), trailing);
    }
}
