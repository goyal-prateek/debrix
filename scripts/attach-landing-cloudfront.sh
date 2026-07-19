#!/usr/bin/env bash
# Attach CloudFront → S3 OAC once AWS verifies the account for CloudFront.
# Prerequisites:
#   - OAC already exists: debrix-landing-oac (Id: EK9PI481V0ZLE)
#   - Bucket: debrix-landing (ap-south-1), private + Block Public Access
# Usage:
#   ./scripts/attach-landing-cloudfront.sh
# Then set GitHub var CLOUDFRONT_DISTRIBUTION_ID to the new distribution id.

set -euo pipefail

export AWS_DEFAULT_REGION="${AWS_DEFAULT_REGION:-ap-south-1}"
BUCKET="debrix-landing"
OAC_ID="${OAC_ID:-EK9PI481V0ZLE}"
ACCOUNT_ID="$(aws sts get-caller-identity --query Account --output text)"
CALLER_REF="debrix-landing-$(date +%s)"
CONFIG="$(mktemp)"
FN_CODE="$(mktemp)"

cleanup() { rm -f "$CONFIG" "$FN_CODE"; }
trap cleanup EXIT

# Astro trailingSlash:never → map /about → /about/index.html for S3 REST origin
cat > "$FN_CODE" <<'EOF'
function handler(event) {
  var request = event.request;
  var uri = request.uri;
  if (uri.endsWith('/')) {
    request.uri = uri + 'index.html';
  } else if (!uri.includes('.')) {
    request.uri = uri + '/index.html';
  }
  return request;
}
EOF

echo "Publishing CloudFront Function (URI rewrite)..."
FN_ETAG="$(aws cloudfront describe-function --name debrix-landing-uri-rewrite --query ETag --output text 2>/dev/null || true)"
if [ -z "$FN_ETAG" ] || [ "$FN_ETAG" = "None" ]; then
  aws cloudfront create-function \
    --name debrix-landing-uri-rewrite \
    --function-config Comment="Rewrite clean URLs to index.html",Runtime=cloudfront-js-2.0 \
    --function-code "fileb://${FN_CODE}" >/dev/null
  FN_ETAG="$(aws cloudfront describe-function --name debrix-landing-uri-rewrite --query ETag --output text)"
else
  aws cloudfront update-function \
    --name debrix-landing-uri-rewrite \
    --if-match "$FN_ETAG" \
    --function-config Comment="Rewrite clean URLs to index.html",Runtime=cloudfront-js-2.0 \
    --function-code "fileb://${FN_CODE}" >/dev/null
  FN_ETAG="$(aws cloudfront describe-function --name debrix-landing-uri-rewrite --query ETag --output text)"
fi

aws cloudfront publish-function --name debrix-landing-uri-rewrite --if-match "$FN_ETAG" >/dev/null
FN_ARN="$(aws cloudfront describe-function --name debrix-landing-uri-rewrite --query 'FunctionSummary.FunctionMetadata.FunctionARN' --output text)"

cat > "$CONFIG" <<EOF
{
  "CallerReference": "${CALLER_REF}",
  "Comment": "Debrix landing (S3 origin via OAC)",
  "Enabled": true,
  "DefaultRootObject": "index.html",
  "Origins": {
    "Quantity": 1,
    "Items": [
      {
        "Id": "s3-debrix-landing",
        "DomainName": "${BUCKET}.s3.ap-south-1.amazonaws.com",
        "S3OriginConfig": { "OriginAccessIdentity": "" },
        "OriginAccessControlId": "${OAC_ID}"
      }
    ]
  },
  "DefaultCacheBehavior": {
    "TargetOriginId": "s3-debrix-landing",
    "ViewerProtocolPolicy": "redirect-to-https",
    "AllowedMethods": {
      "Quantity": 2,
      "Items": ["GET", "HEAD"],
      "CachedMethods": { "Quantity": 2, "Items": ["GET", "HEAD"] }
    },
    "Compress": true,
    "CachePolicyId": "658327ea-f89d-4fab-a63d-7e88639e58f6",
    "OriginRequestPolicyId": "88a5eaf4-2fd4-4709-b370-b4c650ea3fcf",
    "FunctionAssociations": {
      "Quantity": 1,
      "Items": [
        {
          "FunctionARN": "${FN_ARN}",
          "EventType": "viewer-request"
        }
      ]
    }
  },
  "PriceClass": "PriceClass_100",
  "HttpVersion": "http2and3",
  "ViewerCertificate": {
    "CloudFrontDefaultCertificate": true,
    "MinimumProtocolVersion": "TLSv1.2_2021"
  }
}
EOF

echo "Creating CloudFront distribution..."
DIST_JSON="$(aws cloudfront create-distribution --distribution-config "file://${CONFIG}")"
DIST_ID="$(echo "$DIST_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin)["Distribution"]["Id"])')"
DIST_DOMAIN="$(echo "$DIST_JSON" | python3 -c 'import json,sys; print(json.load(sys.stdin)["Distribution"]["DomainName"])')"

echo "Updating bucket policy for OAC ${OAC_ID} + deny insecure transport..."
aws s3api put-bucket-policy --bucket "$BUCKET" --policy "$(cat <<EOF
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Sid": "AllowCloudFrontServicePrincipalRead",
      "Effect": "Allow",
      "Principal": { "Service": "cloudfront.amazonaws.com" },
      "Action": "s3:GetObject",
      "Resource": "arn:aws:s3:::${BUCKET}/*",
      "Condition": {
        "StringEquals": {
          "AWS:SourceArn": "arn:aws:cloudfront::${ACCOUNT_ID}:distribution/${DIST_ID}"
        }
      }
    },
    {
      "Sid": "DenyInsecureTransport",
      "Effect": "Deny",
      "Principal": "*",
      "Action": "s3:*",
      "Resource": [
        "arn:aws:s3:::${BUCKET}",
        "arn:aws:s3:::${BUCKET}/*"
      ],
      "Condition": {
        "Bool": { "aws:SecureTransport": "false" }
      }
    }
  ]
}
EOF
)"

echo
echo "Done."
echo "  Distribution ID : ${DIST_ID}"
echo "  Domain          : https://${DIST_DOMAIN}"
echo
echo "Set GitHub variable:"
echo "  gh variable set CLOUDFRONT_DISTRIBUTION_ID --repo goyal-prateek/debrix --body ${DIST_ID}"
echo
echo "No WAF attached (extra cost). Add AWS WAF later only if you need bot/rate protection."
