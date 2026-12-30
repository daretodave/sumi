//! Standards-mode glue for tables (cargo feature `table`): a child module of `standards`, so it can use `Sd` and `Cx`.

use super::*;
use crate::layout::table::{self, Host, Run, TDisp};

impl Host for Sd<'_> {
    fn begin(&mut self) -> (TaffyTree<usize>, usize) {
        self.b.own.push(false);
        self.members.push(vec![]);
        (std::mem::replace(&mut self.b.tree, TaffyTree::new()), 0)
    }
    fn end(&mut self, token: (TaffyTree<usize>, usize)) -> (TaffyTree<usize>, Vec<usize>) {
        self.b.own.pop();
        let own = std::mem::replace(&mut self.b.tree, token.0);
        (own, self.members.pop().unwrap_or_default())
    }
    fn mk(&mut self, style: Rc<Style>, kind: BoxKind, children: Vec<usize>, tag: &str) -> usize {
        Sd::mk(self, style, kind, children, tag, None)
    }
    fn content(&mut self, style: &Rc<Style>, kids: &[NodeId]) -> Vec<usize> {
        self.block_children(style, kids)
    }
    fn patch(&mut self, idx: usize, f: &mut dyn FnMut(&mut taffy::Style)) {
        Sd::patch(self, idx, |t| f(t));
    }
    fn skipped(&self, id: NodeId) -> bool {
        Sd::skipped(self, id)
    }
    fn bx(&mut self, i: usize) -> &mut LBox {
        &mut self.b.boxes[i]
    }
    fn std(&self) -> bool {
        true
    }
    fn parent_is_flex(&self, id: NodeId) -> bool {
        let Some(p) = self.b.dom.nodes[id].parent else { return false };
        matches!(side(p).disp, SD::Flex | SD::InlineFlex | SD::Grid | SD::InlineGrid)
    }
}

impl Run for Cx<'_, '_> {
    fn run(&mut self, tree: &mut TaffyTree<usize>, node: TNode, avail: Size<AvailableSpace>) {
        run_tree(self, tree, node, avail);
    }
    fn read(&mut self, tree: &TaffyTree<usize>, members: &[usize]) {
        for &i in members {
            let Ok(l) = tree.layout(self.b.boxes[i].node) else { continue };
            let l = *l;
            let bx = &mut self.b.boxes[i];
            bx.exact_w = tree.unrounded_layout(bx.node).size.width;
            bx.x = l.location.x;
            bx.y = l.location.y;
            bx.w = l.size.width;
            bx.h = l.size.height;
            bx.border = [l.border.top, l.border.right, l.border.bottom, l.border.left];
            bx.padding = [l.padding.top, l.padding.right, l.padding.bottom, l.padding.left];
        }
        if self.measuring {
            settle_members(self, members);
        } else {
            finalize_members(self, members);
        }
    }
    fn lbox(&mut self, i: usize) -> &mut LBox {
        &mut self.b.boxes[i]
    }
}

/// Hook for `Sd::element`: table-typed elements.
pub(super) fn element(sd: &mut Sd, id: NodeId) -> Option<usize> {
    if !sd.b.styles[id].as_ref().is_some_and(|s| s.tbl.is_some()) {
        return None;
    }
    let (dom, styles) = (sd.b.dom, sd.b.styles);
    table::build(sd, dom, styles, id)
}

/// Hook for `Sd::cls`: 1 = inline-level atomic, 2 = block-level, 0 = not a table box.
pub(super) fn cls(st: &Style) -> u8 {
    match st.tbl.as_ref().map(|t| t.disp) {
        Some(TDisp::InlineTable) => 1,
        Some(_) => 2,
        None => 0,
    }
}

/// Hook for `read_members`: finalizes tables whose leaf just got its layout.
pub(super) fn finalize_tables(cx: &mut Cx, members: &[usize]) {
    for &m in members {
        if table::is_table(m) {
            table::finalize(cx, m);
        }
    }
}

/// Hook for `measure`.
pub(super) fn measure(cx: &mut Cx, i: usize, known: Size<Option<f32>>, av: Size<AvailableSpace>) -> Option<Size<f32>> {
    if table::is_table(i) {
        Some(table::measure(cx, i, known, av))
    } else {
        None
    }
}
