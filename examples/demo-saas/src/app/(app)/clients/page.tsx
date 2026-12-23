import Link from "next/link";

export default function ClientsPage() {
  return (
    <main>
      <h1>Clients</h1>
      <Link href="/quotes/new">Create quote for client</Link>
    </main>
  );
}
