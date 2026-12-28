import { useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { invoke, type Product } from "../api";
import { useUi } from "../state";
import { Area, Button, Notice } from "../ui";

export function NewProduct({ onClose, onCreated }: { onClose?: () => void; onCreated: () => void }) {
  const client = useQueryClient();
  const { setProduct, go } = useUi();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function create() {
    try {
      const product = await invoke<Product>("create_product", { name, description });
      if (folder) await invoke("add_source", { product: product.id, path: folder });
      await client.invalidateQueries({ queryKey: ["products"] });
      setProduct(product.id);
      // Straight to what happens next: review the scan, or describe direction.
      go(folder ? "sources" : "strategy");
      onCreated();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="flex h-full items-center justify-center overflow-y-auto p-8">
      <form
        className="w-full max-w-lg space-y-5"
        onSubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <div>
          <h1 className="text-2xl font-semibold">New product</h1>
          <p className="mt-1 text-muted">Only a name is needed. Everything else can come later.</p>
        </div>
        {error && <Notice tone="brick">{error}</Notice>}
        <label className="block">
          <span className="mb-1 block font-medium">Name</span>
          <input autoFocus required value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded-md border border-line bg-white p-2.5" />
        </label>
        <label className="block">
          <span className="mb-1 block font-medium">What is it, and who is it for? <span className="font-normal text-muted">Optional</span></span>
          <Area rows={3} value={description} onChange={(e) => setDescription(e.target.value)} />
        </label>
        <div>
          <Button onClick={async () => setFolder((await open({ directory: true })) ?? folder)}>
            <FolderOpen size={15} /> {folder ? "Change folder" : "Add folder"}
          </Button>
          <p className="mt-1.5 break-all text-[13px] text-muted">{folder ?? "A Git checkout or ordinary folder on this computer. Your files are never modified."}</p>
        </div>
        <div className="flex gap-2">
          <Button primary type="submit" disabled={!name.trim()}>{folder ? "Create product" : "Start without sources"}</Button>
          {onClose && <Button onClick={onClose}>Cancel</Button>}
        </div>
      </form>
    </div>
  );
}
