import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

const repositoryRoot = resolve(import.meta.dirname, "../../../../");

function readRepositoryFile(path: string): string {
  return readFileSync(resolve(repositoryRoot, path), "utf8");
}

describe("admin production release contract", () => {
  it("uses pinned actions and exact OIDC deployment without static AWS keys", () => {
    const ci = readRepositoryFile(".github/workflows/admin-ci.yml");
    const deploy = readRepositoryFile(".github/workflows/deploy-admin.yml");
    const workflows = `${ci}\n${deploy}`;

    expect(workflows).not.toMatch(/uses:\s+\S+@v\d/);
    expect(deploy).toContain("id-token: write");
    expect(deploy).toContain("role-to-assume: ${{ env.AWS_ROLE_ARN }}");
    expect(deploy).toContain("unset-current-credentials: true");
    expect(deploy).not.toContain("AWS_ACCESS_KEY_ID");
    expect(deploy).not.toContain("AWS_SECRET_ACCESS_KEY");
    expect(deploy).toContain("releases/${RELEASE_REF}/");
    expect(deploy).toContain("diff -qr apps/admin/dist");
  });

  it("keeps S3 private and delegates DNS to the existing Cloudflare zone", () => {
    const template = readRepositoryFile("infra/admin-portal.yml");

    expect(template).toContain("BlockPublicAcls: true");
    expect(template).toContain("RestrictPublicBuckets: true");
    expect(template).toContain("SigningBehavior: always");
    expect(template).toContain("VersioningConfiguration:");
    expect(template).toContain("s3:GetEncryptionConfiguration");
    expect(template).not.toContain("s3:GetBucketEncryption");
    expect(template).toContain("GitHubOidcSubject:");
    expect(template).toContain("AdminDnsTarget:");
    expect(template).not.toContain("AWS::Route53");
    expect(template).not.toContain("HostedZoneId");
    expect(template).not.toContain("WebsiteConfiguration");
  });

  it("applies the required browser security and cache boundaries", () => {
    const template = readRepositoryFile("infra/admin-portal.yml");
    const htmlPolicy = template.slice(
      template.indexOf("AdminHtmlCachePolicy:"),
      template.indexOf("AdminAssetCachePolicy:"),
    );

    expect(template).toContain("frame-ancestors 'none'");
    expect(template).toContain("ReferrerPolicy: no-referrer");
    expect(template).toContain("FrameOption: DENY");
    expect(template).toContain("X-Robots-Tag");
    expect(template).toContain('Value: noindex, nofollow, noarchive');
    expect(template).toContain("DefaultTTL: 0");
    expect(template).toContain("DefaultTTL: 31536000");
    expect(htmlPolicy).toContain("EnableAcceptEncodingBrotli: false");
    expect(htmlPolicy).toContain("EnableAcceptEncodingGzip: false");
  });
});
