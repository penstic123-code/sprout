//! 增量：快照里的块和表里的块比哈希，只给变了的块算向量。

use std::collections::{HashMap, HashSet};

use kb_domain::{BlockVec, Id, Node};

use crate::{
    blocks::{self, Block},
    embedder::Embedder,
};

/// 还没算的块：(节点, 块键, 文本, 哈希)；和表里有但已经不存在的块。
pub struct Todo {
    pub embed: Vec<(Id, u32, String, String)>,
    pub remove: Vec<(Id, u32)>,
}

/// 每张卡引用的附件切好的块（blocks::attached）：只在那张卡的附件文字变了时重切。
pub type Files = HashMap<Id, Vec<Block>>;

pub fn plan(nodes: &HashMap<Id, Node>, files: &Files, have: &HashMap<(Id, u32), String>) -> Todo {
    let mut live = HashSet::new();
    let mut embed = Vec::new();
    for node in nodes.values() {
        let body = blocks::split(node);
        // 正文和附件里一样的块只算一次（块键是内容哈希）
        for b in body.iter().chain(files.get(&node.id).into_iter().flatten()) {
            if live.insert((node.id, b.key)) && have.get(&(node.id, b.key)) != Some(&b.hash) {
                embed.push((node.id, b.key, b.text.clone(), b.hash.clone()));
            }
        }
    }
    let remove = have.keys().filter(|k| !live.contains(k)).copied().collect();
    Todo { embed, remove }
}

/// 做完 `todo`：按批算向量，每批交给 `sink`（写库、更新内存索引），并更新 `have`。返回算了多少块。
pub fn run(todo: Todo, have: &mut HashMap<(Id, u32), String>, embedder: &dyn Embedder, batch: usize, sink: &mut dyn FnMut(Vec<BlockVec>, Vec<(Id, u32)>) -> Result<(), String>) -> Result<usize, String> {
    for k in &todo.remove {
        have.remove(k);
    }
    if !todo.remove.is_empty() {
        sink(Vec::new(), todo.remove)?;
    }
    let total = todo.embed.len();
    for chunk in todo.embed.chunks(batch.max(1)) {
        let texts: Vec<String> = chunk.iter().map(|c| c.2.clone()).collect();
        let vecs = embedder.embed(&texts)?;
        let put: Vec<BlockVec> = chunk.iter().zip(vecs).map(|((id, block, _, hash), vec)| BlockVec { id: *id, block: *block, hash: hash.clone(), vec }).collect();
        put.iter().for_each(|v| {
            have.insert((v.id, v.block), v.hash.clone());
        });
        sink(put, Vec::new())?;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use kb_domain::{extract::Attachment, Status};

    use super::*;
    use crate::{embedders::fake::Fake, fusion::rrf};

    fn node(n: u128, title: &str, body: &str) -> Node {
        Node { id: Id(n), kind: "note".into(), status: Status::default(), title: title.into(), body: body.into(), aliases: vec![] }
    }

    fn sync_all(nodes: &HashMap<Id, Node>, have: &mut HashMap<(Id, u32), String>) -> usize {
        run(plan(nodes, &Files::new(), have), have, &Fake, 4, &mut |_, _| Ok(())).unwrap()
    }

    /// 增量：改一张卡只重算它变了的块；RRF：两个榜都靠前的排最前。
    #[test]
    fn only_changed_blocks_are_recomputed_and_rrf_orders() {
        let mut nodes: HashMap<Id, Node> = [node(1, "猫", "第一段

第二段"), node(2, "狗", "汪")].into_iter().map(|n| (n.id, n)).collect();
        let mut have = HashMap::new();
        assert_eq!(sync_all(&nodes, &mut have), 5);
        assert_eq!(sync_all(&nodes, &mut have), 0);
        nodes.get_mut(&Id(1)).unwrap().body = "第一段

改过的第二段".into();
        assert_eq!(sync_all(&nodes, &mut have), 1);
        // 在两段中间插一段：只多算新的这一块，后面的块不动。
        nodes.get_mut(&Id(1)).unwrap().body = "第一段

新插的

改过的第二段".into();
        assert_eq!(sync_all(&nodes, &mut have), 1);
        nodes.remove(&Id(2));
        let todo = plan(&nodes, &Files::new(), &have);
        assert_eq!((todo.embed.len(), todo.remove.len()), (0, 2));
        // 附件文字：一页按行攒块，超过 chunk 字就拆成几块
        let pages = |file: &str, texts: &[&str]| Attachment { node: Id(1), file: file.into(), pages: texts.iter().map(|t| t.to_string()).collect() };
        let att = vec![pages("files/a.pdf", &["甲\n乙", "", "", "丙丙丙丙丙丙\n丁丁丁丁丁丁"])];
        assert_eq!(plan(&nodes, &Files::from([(Id(1), blocks::attached(&att, 10))]), &have).embed.len(), 2 + 1);
        assert_eq!(plan(&nodes, &Files::from([(Id(1), blocks::attached(&att, 400))]), &have).embed.len(), 2);

        let (a, b, c) = (Id(1), Id(2), Id(3));
        assert_eq!(rrf(&[vec![a, b], vec![c, b]], 60.0), vec![b, a, c]);
    }
}
