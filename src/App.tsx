import { useQuery } from "@tanstack/react-query";
import { Compass, FolderGit2, Lightbulb, Map as MapIcon, MessageSquare, Package, Plus, Settings as Cog } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { invoke, type Product } from "./api";
import { Chat } from "./features/Chat";
import { useDoneCheck } from "./features/Done";
import { Ideas } from "./features/Ideas";
import { NewProduct } from "./features/NewProduct";
import { Plan } from "./features/Plan";
import { ProductPages } from "./features/ProductPages";
import { Settings } from "./features/Settings";
import { Sources } from "./features/Sources";
import { StrategyPage } from "./features/StrategyPage";
import { useAction, useUi, type View } from "./state";
import { Contained, Mark, Notice } from "./ui";

const MENU: { view: View; label: string; icon: typeof Compass }[] = [
  { view: "ideas", label: "Ideas", icon: Lightbulb },
  { view: "roadmap", label: "Plan", icon: MapIcon },
  { view: "product", label: "Product", icon: Package },
  { view: "strategy", label: "Strategy", icon: Compass },
  { view: "sources", label: "Sources", icon: FolderGit2 },
  { view: "settings", label: "Settings", icon: Cog },
];

const PAGES: Record<Exclude<View, "settings">, (props: { product: string }) => React.ReactNode> = {
  strategy: StrategyPage,
  product: ProductPages,
  ideas: Ideas,
  roadmap: Plan,
  sources: Sources,
};

export function App() {
  const products = useQuery({ queryKey: ["products"], queryFn: () => invoke<Product[]>("list_products") });
  const { product, setProduct } = useUi();
  const [adding, setAdding] = useState(false);
  const list = products.data;

  useEffect(() => {
    if (!product && list?.length) {
      const last = localStorage.getItem("last-product");
      setProduct(list.find((p) => p.id === last)?.id ?? list[0].id);
    }
  }, [product, list, setProduct]);
  useEffect(() => {
    if (product) localStorage.setItem("last-product", product);
  }, [product]);

  if (products.error) return <div className="p-8"><Notice tone="error">{String(products.error)}</Notice></div>;
  if (!list) return null;
  if (adding || !list.length) return <NewProduct onClose={list.length ? () => setAdding(false) : undefined} onCreated={() => setAdding(false)} />;
  if (!product) return null;
  // Keyed by product: nothing half-typed or half-open carries across a switch.
  return <Workspace key={product} product={product} products={list} onAdd={() => setAdding(true)} />;
}

function Workspace({ product, products, onAdd }: { product: string; products: Product[]; onAdd: () => void }) {
  const { view, go, setProduct, chatOpen, toggleChat } = useUi();
  const action = useAction(product);
  useDoneCheck(product);
  const Page = view === "settings" ? null : PAGES[view];
  // Ideas open in place, in their table.
  const record = useUi((s) => (s.view === "ideas" ? null : s.open[s.view]));
  const main = useRef<HTMLElement>(null);
  // Every record opens at its top, not at the list's scroll position.
  useEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [view, record]);
  return (
    <div className="flex h-full">
      <aside className="flex w-52 shrink-0 flex-col bg-side p-3 text-side-text">
        <p className="mb-4 mt-1 flex items-center gap-2 px-1 text-base font-semibold text-white"><span className="text-brand"><Mark size={26} /></span> Roughly This</p>
        <div className="mb-4 flex gap-1.5">
          <select
            aria-label="Product"
            value={product}
            onChange={(e) => setProduct(e.target.value)}
            className="min-w-0 flex-1 rounded-md bg-side-raised px-2 py-1.5 font-semibold text-white"
          >
            {products.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
          </select>
          <button type="button" aria-label="New product" title="New product" onClick={onAdd} className="rounded-md bg-side-raised px-2 hover:text-white">
            <Plus size={15} />
          </button>
        </div>
        <nav aria-label="Main" className="space-y-0.5">
          {MENU.map(({ view: v, label, icon: Icon }) => (
            <button
              key={v}
              type="button"
              aria-current={view === v ? "page" : undefined}
              onClick={() => go(v, view === v ? null : undefined)}
              className={`flex w-full items-center gap-2.5 rounded-md px-2.5 py-1.5 text-left ${view === v ? "bg-brand font-semibold text-ink" : "hover:bg-side-raised hover:text-white"}`}
            >
              <Icon size={16} /> {label}
            </button>
          ))}
        </nav>
      </aside>
      <main ref={main} className="min-w-0 flex-1 overflow-y-auto">
        {action.error && <div className="px-8 pt-4"><Notice tone="error" onDismiss={action.dismiss}>{action.error}</Notice></div>}
        <Contained key={view}>{Page ? <Page product={product} /> : <Settings />}</Contained>
      </main>
      {chatOpen ? (
        <Contained><Chat product={product} /></Contained>
      ) : (
        <button type="button" aria-label="Open conversation" title="Open conversation" onClick={toggleChat} className="shrink-0 border-l border-line bg-panel px-2 hover:bg-paper">
          <MessageSquare size={16} />
        </button>
      )}
    </div>
  );
}
