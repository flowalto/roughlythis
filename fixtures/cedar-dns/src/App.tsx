import { BrowserRouter, NavLink, Route, Routes } from "react-router";
import { ActivityLog } from "./pages/ActivityLog";
import { AdvancedSettings } from "./pages/AdvancedSettings";
import { Billing } from "./pages/Billing";
import { DnsEditor } from "./pages/DnsEditor";
import { DomainDetail } from "./pages/DomainDetail";
import { DomainList } from "./pages/DomainList";
import { RenewalSettings } from "./pages/RenewalSettings";
import { Team } from "./pages/Team";
import { TransferIn } from "./pages/TransferIn";
import { TransferOut } from "./pages/TransferOut";

export function App() {
  return (
    <BrowserRouter>
      <nav aria-label="Main">
        <NavLink to="/">Domains</NavLink>
        <NavLink to="/billing">Billing</NavLink>
        <NavLink to="/team">Team</NavLink>
        <NavLink to="/settings/advanced">Advanced settings</NavLink>
      </nav>
      <Routes>
        <Route path="/" element={<DomainList />} />
        <Route path="/transfer" element={<TransferIn />} />
        <Route path="/domains/:domain" element={<DomainDetail />} />
        <Route path="/domains/:domain/renewal" element={<RenewalSettings />} />
        <Route path="/domains/:domain/dns" element={<DnsEditor />} />
        <Route path="/domains/:domain/transfer" element={<TransferOut />} />
        <Route path="/billing" element={<Billing />} />
        <Route path="/team" element={<Team />} />
        <Route path="/activity" element={<ActivityLog />} />
        <Route path="/settings/advanced" element={<AdvancedSettings />} />
      </Routes>
    </BrowserRouter>
  );
}
