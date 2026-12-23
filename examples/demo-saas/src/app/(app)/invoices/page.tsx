import Link from "next/link";

export default function InvoicesPage() {
  return (
    <main>
      <h1>Invoices</h1>
      <Link href="/settings/billing">Billing settings</Link>
    </main>
  );
}
