import Link from "next/link";

function Drawer({ children }: { children: React.ReactNode }) {
  return <aside>{children}</aside>;
}

export function QuoteDrawer({ quoteId }: { quoteId: string }) {
  return (
    <Drawer>
      <h2>Quick quote actions</h2>
      <Link href="/quotes/new">Duplicate quote</Link>
      <Link href={`/quotes/${quoteId}`}>Open full detail</Link>
    </Drawer>
  );
}
