import Link from "next/link";

export default function SignupPage() {
  return (
    <main>
      <h1>Create account</h1>
      <Link href="/onboarding">Continue to onboarding</Link>
      <Link href="/login">Already registered</Link>
    </main>
  );
}
