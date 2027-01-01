import { useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, GitBranch } from "lucide-react";
import { useState } from "react";
import { invoke, type Product } from "../api";
import { useUi } from "../state";
import { Area, Button, Mark, Notice } from "../ui";
import { setUpNote } from "./Inbox";
import { RepoPicker } from "./RepoPicker";

export function NewProduct({ onClose, onCreated }: { onClose?: () => void; onCreated: () => void }) {
  const client = useQueryClient();
  const { setProduct, go, setJob, setNote } = useUi();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [folder, setFolder] = useState<string | null>(null);
  const [repo, setRepo] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function create() {
    try {
      const product = await invoke<Product>("create_product", { name, description });
      try {
        // The repository first: a folder that is not in one is only taken after it.
        if (repo) await invoke("add_github_source", { product: product.id, repo });
        if (folder) setNote(product.id, setUpNote(await invoke("add_source", { product: product.id, path: folder })));
      } catch (e) {
        // The product exists now. Its Sources page says what was refused and is where to fix it.
        setJob(`action:${product.id}`, { step: "", error: String(e) });
      }
      await client.invalidateQueries({ queryKey: ["products"] });
      setProduct(product.id);
      // Straight to what happens next: review the scan, or describe direction.
      go(folder || repo ? "sources" : "strategy");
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
          <span className="mb-4 inline-block rounded-xl bg-side p-2 text-brand"><Mark size={32} /></span>
          <h1 className="text-2xl font-semibold">New product</h1>
          <p className="mt-1 text-muted">You can start with just a name and connect GitHub after.</p>
        </div>
        {error && <Notice tone="error">{error}</Notice>}
        <label className="block">
          <span className="mb-1 block font-medium">Name</span>
          <input autoFocus required value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded-md border border-line bg-white p-2.5" />
        </label>
        <label className="block">
          <span className="mb-1 block font-medium">What is it, and who is it for? <span className="font-normal text-muted">Optional</span></span>
          <Area rows={3} value={description} onChange={(e) => setDescription(e.target.value)} />
        </label>
        <div>
          <div className="flex gap-2">
            <Button onClick={async () => setFolder((await open({ directory: true })) ?? folder)}>
              <FolderOpen size={15} /> {folder ? "Change folder" : "Add folder"}
            </Button>
            <Button onClick={() => setPicking(true)}><GitBranch size={15} /> {repo ? "Change GitHub repository" : "Connect GitHub"}</Button>
          </div>
          {folder && <p className="mt-1.5 break-all text-[13px] text-muted">Folder: {folder}</p>}
          {repo && <p className="mt-1.5 break-all text-[13px] text-muted">GitHub: {repo}</p>}
          {!folder && !repo && <p className="mt-1.5 text-[13px] text-muted">Your product has to be on GitHub, because that is where I see what is finished. If your folder is already a checkout of its repository, adding the folder is enough.</p>}
          {folder && <p className="mt-1.5 text-[13px] text-muted">Claude Code gets an inbox in this folder, and a short section in its CLAUDE.md about how to use it. Your code is never changed.</p>}
        </div>
        {picking && <RepoPicker onCancel={() => setPicking(false)} onPick={(picked) => { setRepo(picked); setPicking(false); }} />}
        <div className="flex gap-2">
          <Button primary type="submit" disabled={!name.trim()}>Create product</Button>
          {onClose && <Button onClick={onClose}>Cancel</Button>}
        </div>
      </form>
    </div>
  );
}
