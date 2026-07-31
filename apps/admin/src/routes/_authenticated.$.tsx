import { createFileRoute, Link } from "@tanstack/react-router";

export const Route = createFileRoute("/_authenticated/$")({
  component: ProtectedNotFound,
});

function ProtectedNotFound() {
  return (
    <div className="page">
      <section className="error-panel" aria-labelledby="not-found-title">
        <p className="eyebrow">Admin portal</p>
        <h1 id="not-found-title">Page not found</h1>
        <p>This admin route does not exist.</p>
        <Link className="button button-primary" to="/invitations">
          Go to invitations
        </Link>
      </section>
    </div>
  );
}
