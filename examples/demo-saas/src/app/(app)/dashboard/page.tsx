import Link from "next/link";

export default function DashboardPage() {
  return (
    <main>
      <h1>Dashboard</h1>
      <Link href="/quotes">View quotes</Link>
      <Link href="/invoices">View invoices</Link>
    </main>
  );
}
