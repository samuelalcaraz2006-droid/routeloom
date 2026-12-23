import Link from "next/link";
import { QuoteDrawer } from "@/components/QuoteDrawer";

export default function QuotesPage() {
  return (
    <main>
      <h1>Quotes</h1>
      <Link href="/quotes/new">New quote</Link>
      <QuoteDrawer quoteId="q_101" />
    </main>
  );
}
