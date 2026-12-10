use std::{ops::Range, sync::Arc};

pub const IMAGE: char = '\u{fffc}';
pub const RULE: char = '\u{2500}';
pub const CELL: char = '\t';
pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const STRIKE: u8 = 4;
pub const LINE_SEPARATOR: char = '\u{2028}';
pub const PARAGRAPH_SEPARATOR: char = '\u{2029}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreak {
    #[default]
    Soft,
    Hard,
    Paragraph,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub alt: String,
    pub path: String,
    pub width: Option<u32>,
    pub title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Block {
    #[default]
    Paragraph,
    Heading(u8),
    Quote,
    Bullet,
    Number(u32),
    Rule,
    TableHead,
    TableRow,
    Literal,
}

impl Block {
    pub fn table(self) -> bool { matches!(self, Self::TableHead | Self::TableRow) }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atom {
    pub ch: char,
    pub style: u8,
    pub block: Block,
    pub picture: Option<Arc<Picture>>,
    pub link: Option<Arc<Link>>,
    pub line_break: LineBreak,
}

impl Atom {
    pub fn new(ch: char, block: Block) -> Self {
        Self { ch, style: 0, block, picture: None, link: None, line_break: LineBreak::Soft }
    }

    pub fn image(picture: Picture, block: Block) -> Self {
        Self { picture: Some(Arc::new(picture)), ..Self::new(IMAGE, block) }
    }

    pub fn newline(block: Block, line_break: LineBreak) -> Self {
        Self { line_break, ..Self::new('\n', block) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub atoms: Vec<Atom>,
    pub tail: Block,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureDestination {
    Boundary(usize),
    Cell { row: usize, column: usize },
}

pub enum TableSizeError { Empty, TooLarge }

impl Document {
    pub fn text(&self) -> String { self.atoms.iter().map(|atom| atom.ch).collect() }
    pub fn len(&self) -> usize { self.atoms.len() }

    pub fn start(&self, index: usize) -> usize {
        self.atoms[..index.min(self.len())].iter().rposition(|atom| atom.ch == '\n').map_or(0, |i| i + 1)
    }

    pub fn end(&self, index: usize) -> usize {
        let index = index.min(self.len());
        self.atoms[index..].iter().position(|atom| atom.ch == '\n').map_or(self.len(), |i| i + index)
    }

    pub fn block(&self, index: usize) -> Block {
        self.atoms.get(self.start(index)).map_or(self.tail, |atom| atom.block)
    }

    pub fn style(&self, index: usize) -> u8 {
        if let Some(previous) = index.checked_sub(1).and_then(|i| self.atoms.get(i)) {
            if previous.ch != '\n' { return previous.style; }
            if let Some(next) = self.atoms.get(index).filter(|atom| atom.ch != '\n') { return next.style; }
            if previous.line_break == LineBreak::Hard {
                return index.checked_sub(2).and_then(|i| self.atoms.get(i)).map_or(0, |atom| atom.style);
            }
        }
        self.atoms.get(index).map_or(0, |atom| atom.style)
    }

    pub fn replace(&mut self, range: Range<usize>, text: &str, style: Option<u8>) -> usize {
        let start = range.start.min(self.len());
        let end = range.end.clamp(start, self.len());
        let mut block = self.block(start);
        if start == self.start(start) {
            let starts_block = |at: usize| matches!(self.atoms.get(at).map(|atom| atom.block),
                Some(Block::Heading(_) | Block::TableHead));
            if start == end && starts_block(start) && (text == "\n" || text.strip_prefix(PARAGRAPH_SEPARATOR) == Some("")) {
                self.atoms.insert(start, Atom::newline(Block::Paragraph, LineBreak::Soft));
                return 1;
            }
            if end == start + 1 && text.is_empty() && block == Block::Paragraph &&
                self.atoms[start].ch == '\n' && starts_block(end)
            {
                self.atoms.remove(start);
                return 0;
            }
        }
        let style = style.unwrap_or_else(|| self.style(start));
        let link = start.checked_sub(1).and_then(|i| self.atoms[i].link.as_ref())
            .filter(|left| self.atoms.get(end).and_then(|atom| atom.link.as_ref()) == Some(*left))
            .cloned();
        let mut inserted = Vec::new();
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        let caret_on_rule = block == Block::Rule && start == end;
        if caret_on_rule && text.chars().any(|ch| ch != '\n') {
            if start == self.start(start) {
                text.push('\n');
                block = Block::Paragraph;
            } else {
                text.insert(0, '\n');
            }
        }
        let mut line_has_content = start > self.start(start);
        for ch in text.chars() {
            if ch == IMAGE || ch == '\0' { continue; }
            if matches!(ch, '\n' | LINE_SEPARATOR | PARAGRAPH_SEPARATOR) {
                let kind = match (ch, block) {
                    (LINE_SEPARATOR, Block::Paragraph | Block::Quote | Block::Bullet | Block::Number(_)) => LineBreak::Hard,
                    (PARAGRAPH_SEPARATOR, Block::Paragraph | Block::Heading(_) | Block::Quote) if line_has_content => LineBreak::Paragraph,
                    _ => LineBreak::Soft,
                };
                inserted.push(Atom::newline(block, kind));
                block = match (block, kind) {
                    (Block::Number(n), LineBreak::Soft) => Block::Number(n.saturating_add(1)),
                    (Block::Number(_) | Block::Bullet | Block::Quote | Block::Literal, _) => block,
                    _ => Block::Paragraph,
                };
                line_has_content = false;
            } else {
                inserted.push(Atom { style, link: link.clone(), ..Atom::new(ch, block) });
                line_has_content = true;
            }
        }
        let len = inserted.len();
        self.atoms.splice(start..end, inserted);
        let after = start + len;
        if !(caret_on_rule && after < self.len() && self.atoms[after].ch == RULE) {
            if block == Block::Rule && !self.atoms[self.start(after)..self.end(after)].iter().any(|atom| atom.ch == RULE) {
                block = Block::Paragraph;
            }
            self.set_block(after..after, block);
        }
        len
    }

    pub fn set_block(&mut self, selection: Range<usize>, block: Block) {
        let first = self.start(selection.start);
        let last = self.end(selection.end.saturating_sub(usize::from(!selection.is_empty())));
        let until = (last + 1).min(self.len());
        let mut current = block;
        for atom in &mut self.atoms[first..until] {
            atom.block = current;
            if atom.ch == '\n' && atom.line_break != LineBreak::Hard && let Block::Number(n) = current {
                current = Block::Number(n.saturating_add(1));
            }
        }
        if last == self.len() { self.tail = current; }
    }

    pub fn insert_fragment(&mut self, range: Range<usize>, mut fragment: Document) -> usize {
        let start = range.start;
        let mut end = range.end;
        let block = self.block(start);
        let inline = fragment.tail == Block::Paragraph && fragment.atoms.iter().all(|atom| atom.ch != '\n');
        if inline {
            for atom in &mut fragment.atoms { atom.block = block; }
            let after = start + fragment.len();
            self.atoms.splice(range, fragment.atoms);
            if after == self.len() { self.tail = block; }
            return after;
        }

        if start != self.start(start) {
            fragment.atoms.insert(0, Atom::newline(block, LineBreak::Paragraph));
        }
        let after = start + fragment.len();
        if let Some(next) = self.atoms.get(end) {
            if next.ch != '\n' {
                if fragment.atoms.last().is_none_or(|atom| atom.ch != '\n') {
                    fragment.atoms.push(Atom::newline(fragment.tail, LineBreak::Paragraph));
                }
            } else if fragment.atoms.last().is_some_and(|atom| atom.ch == '\n') {
                // Reuse the break at the end of the replaced line.
                end += 1;
            } else {
                self.atoms[end].block = fragment.tail;
            }
        } else {
            self.tail = fragment.tail;
        }
        self.atoms.splice(start..end, fragment.atoms);
        after
    }

    pub fn insert_picture(&mut self, range: Range<usize>, picture: Picture) -> usize {
        let index = range.start.min(self.len());
        let block = self.block(index);
        self.replace(range, "", None);
        if block.table() && self.block(index).table() {
            self.atoms.insert(index, Atom::image(picture, block));
            return index + 1;
        }
        self.insert_picture_block(index, Arc::new(picture))
    }

    fn insert_picture_block(&mut self, index: usize, picture: Arc<Picture>) -> usize {
        let mut units = Vec::new();
        if index != self.start(index) {
            units.push(Atom::newline(self.block(index), LineBreak::Paragraph));
        }
        units.push(Atom { picture: Some(picture), ..Atom::new(IMAGE, Block::Paragraph) });
        units.push(Atom::newline(Block::Paragraph, LineBreak::Paragraph));
        let len = units.len();
        self.atoms.splice(index..index, units);
        if index + len == self.len() { self.tail = Block::Paragraph; }
        index + len
    }

    pub fn cell(&self, row: usize, column: usize) -> Option<Range<usize>> {
        self.cells(row).nth(column)
    }

    pub fn cells(&self, row: usize) -> impl Iterator<Item = Range<usize>> + '_ {
        let row = row.min(self.len());
        let end = self.end(row);
        let mut start = row;
        let is_table = self.block(row).table();
        let separators = self.atoms[row..end].iter().enumerate()
            .filter_map(move |(offset, atom)| (atom.ch == CELL).then_some(row + offset));
        separators.chain([end]).filter(move |_| is_table).map(move |stop| {
            let range = start..stop;
            start = stop + 1;
            range
        })
    }

    pub fn insert_table(&mut self, cursor: usize, columns: usize, rows: usize) -> Result<usize, TableSizeError> {
        if columns == 0 || rows == 0 { return Err(TableSizeError::Empty); }
        let count = rows.checked_mul(columns).and_then(|count| count.checked_add(1))
            .ok_or(TableSizeError::TooLarge)?;
        let mut table = Vec::new();
        table.try_reserve_exact(count).map_err(|_| TableSizeError::TooLarge)?;
        self.atoms.try_reserve(count).map_err(|_| TableSizeError::TooLarge)?;

        let mut end = self.end(cursor);
        while end + 1 < self.len() && self.block(end + 1) == Block::TableRow {
            end = self.end(end + 1);
        }
        let after = if end < self.len() {
            if end != self.start(end) || self.block(end).table() {
                self.atoms[end].line_break = LineBreak::Paragraph;
            }
            end + 1
        } else {
            if end != self.start(end) {
                table.push(Atom::newline(self.block(end), LineBreak::Paragraph));
            }
            end
        };
        let first = after + table.len();
        for row in 0..rows {
            let block = if row == 0 { Block::TableHead } else { Block::TableRow };
            table.extend((1..columns).map(|_| Atom::new(CELL, block)));
            let separator = if row == rows - 1 && after < self.len() { LineBreak::Paragraph } else { LineBreak::Soft };
            table.push(Atom::newline(block, separator));
        }
        if after == self.len() { self.tail = Block::Paragraph; }
        self.atoms.splice(after..after, table);
        Ok(first)
    }

    fn picture_removal(&self, index: usize) -> Range<usize> {
        let start = self.start(index);
        let end = self.end(index);
        if !self.block(index).table() && self.atoms[start..end].iter().enumerate()
            .all(|(offset, atom)| start + offset == index || atom.ch.is_whitespace())
        {
            if end < self.len() { return start..end + 1; }
            if start > 0 && !self.atoms[start - 1].block.table() { return start - 1..end; }
            return start..end;
        }
        index..index + 1
    }

    pub fn remove_picture(&mut self, index: usize) -> usize {
        if self.atoms.get(index).is_none_or(|atom| atom.picture.is_none()) { return index; }
        let range = self.picture_removal(index);
        let start = range.start;
        self.atoms.drain(range);
        start
    }

    pub fn move_picture(&mut self, index: usize, destination: PictureDestination) -> usize {
        let Some(mut object) = self.atoms.get(index).filter(|atom| atom.picture.is_some()).cloned() else {
            return index;
        };
        let remove = self.picture_removal(index);
        let rebase = |at: usize| at - remove.end.min(at).saturating_sub(remove.start);
        match destination {
            PictureDestination::Cell { row, column } => {
                let Some(cell) = self.cell(row, column) else { return index; };
                if cell.contains(&index) { return index; }
                if self.block(index).table() && self.atoms[cell.clone()].iter().all(|atom| atom.picture.is_some() || atom.ch.is_whitespace()) &&
                    let Some(other) = cell.clone().find(|&at| self.atoms[at].picture.is_some())
                {
                    // The cells and their Markdown separators stay in place.
                    let from = object.picture.take().unwrap();
                    self.atoms[index].picture = self.atoms[other].picture.replace(from);
                    return other;
                }
                object.block = self.block(row);
                let at = rebase(cell.start);
                self.atoms.drain(remove);
                self.atoms.insert(at, object);
                at
            }
            PictureDestination::Boundary(at) => {
                if (remove.start..=remove.end).contains(&at) { return index; }
                let at = rebase(at.min(self.len()));
                self.atoms.drain(remove);
                let end = self.insert_picture_block(at, object.picture.take().unwrap());
                end - 2
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub head: usize,
    pub anchor: usize,
}

impl Selection {
    pub fn caret(index: usize) -> Self { Self { head: index, anchor: index } }
    pub fn range(self) -> Range<usize> { self.head.min(self.anchor)..self.head.max(self.anchor) }
}

#[derive(Default)]
pub struct History {
    undo: Vec<(Document, Selection)>,
    redo: Vec<(Document, Selection)>,
}

impl History {
    pub fn record(&mut self, prior: Document, selection: Selection) {
        self.redo.clear();
        let budget = 600_000;
        if self.undo.len() >= 128 || self.undo.iter().map(|(doc, _)| doc.len()).sum::<usize>() > budget {
            let count = (self.undo.len() / 4).max(1).min(self.undo.len());
            self.undo.drain(..count);
        }
        self.undo.push((prior, selection));
    }

    pub fn step(&mut self, doc: &mut Document, selection: Selection, redo: bool) -> Option<Selection> {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let (next, cursor) = from.pop()?;
        to.push((std::mem::replace(doc, next), selection));
        Some(cursor)
    }
}
