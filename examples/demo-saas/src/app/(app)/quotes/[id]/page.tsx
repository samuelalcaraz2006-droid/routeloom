import Link from "next/link";

export default function QuoteDetailPage() {
  return (
    <main>
      <h1>Quote detail</h1>
      <Link href="/quotes">Back to quotes</Link>
      <Link href="/invoices">Convert to invoice</Link>
    </main>
  );
}
