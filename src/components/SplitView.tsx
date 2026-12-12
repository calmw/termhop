import type { ReactNode } from "react";
import type { Tree } from "../split";

type Props = {
  tree: Tree;
  onChange: (tree: Tree) => void;
  renderLeaf: (id: string) => ReactNode;
};

export function SplitView({ tree, onChange, renderLeaf }: Props) {
  if (tree.kind === "leaf") return <>{renderLeaf(tree.id)}</>;
  const node = tree;
  const horizontal = node.axis === "x";

  function drag(event: React.PointerEvent<HTMLDivElement>) {
    const parent = event.currentTarget.parentElement;
    if (!parent) return;
    const bounds = parent.getBoundingClientRect();
    const move = (pointer: PointerEvent) => {
      const raw = horizontal ? (pointer.clientX - bounds.left) / bounds.width : (pointer.clientY - bounds.top) / bounds.height;
      onChange({ kind: "split", axis: node.axis, a: node.a, b: node.b, ratio: Math.min(0.85, Math.max(0.15, raw)) });
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
  }

  return (
    <div className={horizontal ? "split x" : "split y"}>
      <div className="split-slot" style={{ flex: node.ratio }}>
        <SplitView tree={node.a} onChange={(a) => onChange({ ...node, a })} renderLeaf={renderLeaf} />
      </div>
      <div className="split-bar" onPointerDown={drag} />
      <div className="split-slot" style={{ flex: 1 - node.ratio }}>
        <SplitView tree={node.b} onChange={(b) => onChange({ ...node, b })} renderLeaf={renderLeaf} />
      </div>
    </div>
  );
}
