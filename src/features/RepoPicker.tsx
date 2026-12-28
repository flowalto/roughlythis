import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { type Account, invoke } from "../api";
import { Button, Notice } from "../ui";

/** Chooses a repository the GitHub CLI's login can see, or any public one by name. */
export function RepoPicker({ onPick, onCancel }: { onPick: (repo: string) => void; onCancel: () => void }) {
  const [repo, setRepo] = useState("");
  const account = useQuery({ queryKey: ["github-account"], queryFn: () => invoke<Account>("github_account"), staleTime: 60_000 });
  const repos = account.data?.repos ?? [];
  return (
    <div className="space-y-3 rounded-lg border border-line bg-panel p-4">
      {account.data?.problem && <Notice>{account.data.problem}</Notice>}
      <label className="block">
        <span className="mb-1 block font-medium">GitHub repository</span>
        <input
          autoFocus
          list="github-repos"
          placeholder={account.isLoading ? "Loading your repositories…" : "owner/name"}
          value={repo}
          onChange={(e) => setRepo(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault(); // it may sit inside another form
            if (repo.trim()) onPick(repo.trim());
          }}
          className="w-full rounded-md border border-line bg-white p-2.5"
        />
        <datalist id="github-repos">{repos.map((r) => <option key={r} value={r} />)}</datalist>
      </label>
      <p className="text-[13px] text-muted">Uses the login your GitHub CLI already has, and only to read. If you also add its folder, the two become one source.</p>
      <div className="flex gap-2">
        <Button primary disabled={!repo.trim()} onClick={() => onPick(repo.trim())}>Connect</Button>
        <Button onClick={onCancel}>Cancel</Button>
      </div>
    </div>
  );
}
