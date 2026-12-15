---
title: Alibaba Cloud OSS
description: Store cache objects in a private Alibaba Cloud OSS bucket and let runners download them over the internal network.
---

Use a dedicated private bucket. The server lists objects under `gh-actions-cache/` and cleans up unreferenced data. Give the server permission to list the bucket and read, write, delete and manage multipart uploads under that prefix.

```yaml
environment:
  STORAGE_DRIVER: oss
  STORAGE_OSS_BUCKET: my-ci-cache
  STORAGE_OSS_REGION: cn-beijing
  STORAGE_OSS_INTERNAL: "true"
  ENABLE_DIRECT_DOWNLOADS: "true"
```

Set the bucket name and region ID without an endpoint or scheme. The server uses HTTPS and defaults to the regional internal endpoint. Both the server and runners must be able to reach that endpoint for direct downloads. Setting `STORAGE_OSS_INTERNAL=false` selects the public endpoint and may incur egress charges.

The pinned OpenDAL OSS driver uses OSS V1 signatures. Buckets that require V4 signatures need a compatible signing implementation. Keep existing bucket policies intact.

OpenDAL resolves credentials on the server. Use a dedicated ECS RAM role or supply `ALIBABA_CLOUD_ACCESS_KEY_ID` and `ALIBABA_CLOUD_ACCESS_KEY_SECRET` through your secret manager. Temporary credentials also require `ALIBABA_CLOUD_SECURITY_TOKEN`. Refresh injected credentials before expiry.

Direct downloads are optional. A single object or a completed merge can be served with a presigned GET. Unmerged parts are served through the cache server. Keep token validation enabled and treat signed URLs as secrets. A URL stops working when its signing credentials expire, even if its configured lifetime is longer.

## Integration tests

Use a disposable bucket with test credentials. Set `TEST_STORAGE_DRIVER=oss`, `TEST_OSS_BUCKET` and `TEST_OSS_REGION` before running `cargo test storage_backends`. Set `TEST_OSS_INTERNAL=false` only for public network tests. Each test uses its own prefix. Remove remaining test objects afterwards.
