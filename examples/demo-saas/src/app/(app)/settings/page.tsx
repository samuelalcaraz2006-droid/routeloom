import Link from "next/link";

export default function SettingsPage() {
  return (
    <main>
      <h1>Settings</h1>
      <Link href="/settings/billing">Manage billing</Link>
    </main>
  );
}
