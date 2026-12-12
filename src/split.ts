export type Tree =
  | { kind: "leaf"; id: string }
  | { kind: "split"; axis: "x" | "y"; ratio: number; a: Tree; b: Tree };

export function contains(tree: Tree, id: string): boolean {
  if (tree.kind === "leaf") return tree.id === id;
  return contains(tree.a, id) || contains(tree.b, id);
}

export function leafIds(tree: Tree): string[] {
  if (tree.kind === "leaf") return [tree.id];
  return [...leafIds(tree.a), ...leafIds(tree.b)];
}

export function replaceLeaf(tree: Tree, id: string, next: Tree): Tree {
  if (tree.kind === "leaf") return tree.id === id ? next : tree;
  return { ...tree, a: replaceLeaf(tree.a, id, next), b: replaceLeaf(tree.b, id, next) };
}

export function removeLeaf(tree: Tree, id: string): Tree | null {
  if (tree.kind === "leaf") return tree.id === id ? null : tree;
  const a = removeLeaf(tree.a, id);
  const b = removeLeaf(tree.b, id);
  if (!a) return b;
  if (!b) return a;
  return { ...tree, a, b };
}
