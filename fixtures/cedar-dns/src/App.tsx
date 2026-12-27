import { BrowserRouter, NavLink, Route, Routes } from "react-router";
import { AdvancedSettings } from "./pages/AdvancedSettings";
import { DnsEditor } from "./pages/DnsEditor";
import { DomainDetail } from "./pages/DomainDetail";
import { DomainList } from "./pages/DomainList";
import { RenewalSettings } from "./pages/RenewalSettings";

export function App() {
  return (
    <BrowserRouter>
      <nav aria-label="Main">
        <NavLink to="/">Domains</NavLink>
        <NavLink to="/settings/advanced">Advanced settings</NavLink>
      </nav>
      <Routes>
        <Route path="/" element={<DomainList />} />
        <Route path="/domains/:domain" element={<DomainDetail />} />
        <Route path="/domains/:domain/renewal" element={<RenewalSettings />} />
        <Route path="/domains/:domain/dns" element={<DnsEditor />} />
        <Route path="/settings/advanced" element={<AdvancedSettings />} />
      </Routes>
    </BrowserRouter>
  );
}
