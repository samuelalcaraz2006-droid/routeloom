import Link from "next/link";

export default function AppLayout({ children }: { children: React.ReactNode }) {
  return (
    <div>
      <nav>
        <Link href="/dashboard">Dashboard</Link>
        <Link href="/quotes">Quotes</Link>
        <Link href="/clients">Clients</Link>
        <Link href="/invoices">Invoices</Link>
        <Link href="/settings">Settings</Link>
      </nav>
      {children}
    </div>
  );
}
