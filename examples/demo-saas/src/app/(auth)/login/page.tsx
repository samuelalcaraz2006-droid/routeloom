"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";

export default function LoginPage() {
  const router = useRouter();

  function handleSubmit() {
    router.push("/dashboard");
  }

  return (
    <main>
      <h1>Sign in</h1>
      <button type="button" onClick={handleSubmit}>
        Continue
      </button>
      <Link href="/signup">Need an account?</Link>
    </main>
  );
}
