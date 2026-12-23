import Link from "next/link";

export default function NewQuotePage() {
  return (
    <main>
      <h1>New quote</h1>
      <Link href="/quotes">Back to quotes</Link>
    </main>
  );
}
