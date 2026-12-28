import { type FormEvent, useEffect, useState } from "react";
import { type Member, inviteViewer, listTeam } from "../api";

export function Team() {
  const [members, setMembers] = useState<Member[]>([]);
  const [email, setEmail] = useState("");
  useEffect(() => void listTeam().then(setMembers), []);

  async function invite(event: FormEvent) {
    event.preventDefault();
    const member = await inviteViewer(email);
    setMembers([...members, member]);
    setEmail("");
  }

  return (
    <main>
      <h1>Team</h1>
      <ul>{members.map((m) => <li key={m.id}>{m.email} ({m.role})</li>)}</ul>
      <form onSubmit={invite}>
        <label>Email<input type="email" required value={email} onChange={(e) => setEmail(e.target.value)} /></label>
        <button type="submit">Invite someone to view</button>
        <p>Viewers can see everything but cannot change anything.</p>
      </form>
    </main>
  );
}
