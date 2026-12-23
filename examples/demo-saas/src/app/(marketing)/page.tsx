import Link from "next/link";

export default function HomePage() {
  return (
    <main>
      <h1>Demo SaaS</h1>
      <Link href="/pricing">Pricing</Link>
      <Link href="/login">Sign in</Link>
      <Link href="/signup">Start free</Link>
    </main>
  );
}
