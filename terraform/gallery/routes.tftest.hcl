mock_provider "aws" {}
run "gallery" {
  command = plan
  variables {
    bucket     = "example-gallery"
    api_domain = "example.execute-api.ap-northeast-1.amazonaws.com"
  }
  assert {
    condition     = aws_cloudfront_cache_policy.static.min_ttl == 60 && aws_cloudfront_cache_policy.static.max_ttl == 3600
    error_message = "Static assets require a 60 second minimum and a one hour maximum."
  }
  assert {
    condition     = aws_cloudfront_distribution.site.ordered_cache_behavior[0].path_pattern == "/api/*" && aws_cloudfront_distribution.site.ordered_cache_behavior[0].viewer_protocol_policy == "https-only" && contains(aws_cloudfront_distribution.site.ordered_cache_behavior[0].allowed_methods, "POST") && !contains(aws_cloudfront_distribution.site.ordered_cache_behavior[0].cached_methods, "POST")
    error_message = "API writes require HTTPS and must not be cached."
  }
  assert {
    condition     = aws_cloudfront_cache_policy.public.max_ttl == 3600 && aws_cloudfront_origin_access_control.site.signing_behavior == "always" && aws_cloudfront_origin_access_control.site.description == ""
    error_message = "Check the TTL and S3 signing."
  }
}

run "preserve_existing_origin_ssl_and_tags" {
  command = plan
  variables {
    bucket               = "example-gallery"
    api_domain           = "example.execute-api.ap-northeast-1.amazonaws.com"
    origin_ssl_protocols = ["TLSv1", "TLSv1.1", "TLSv1.2"]
    tags = {
      Environment = "stg"
    }
  }
  assert {
    condition     = one([for o in aws_cloudfront_distribution.site.origin : o.custom_origin_config[0].origin_ssl_protocols if o.origin_id == "api"]) == toset(["TLSv1", "TLSv1.1", "TLSv1.2"]) && aws_cloudfront_distribution.site.tags["Environment"] == "stg"
    error_message = "Preserve existing origin SSL protocols and tags during import."
  }
}

# Terraform 1.10 cannot override computed IDs during plan. Seed only the
# two policies in mock state so the distribution never needs mock destruction.
run "seed_policy_ids" {
  command = apply
  plan_options {
    target = [aws_cloudfront_cache_policy.public, aws_cloudfront_cache_policy.static]
  }
  variables {
    bucket     = "example-gallery"
    api_domain = "example.execute-api.ap-northeast-1.amazonaws.com"
  }
  override_resource {
    target = aws_cloudfront_cache_policy.public
    values = { id = "public" }
  }
  override_resource {
    target = aws_cloudfront_cache_policy.static
    values = { id = "static" }
  }
}

run "public_cache_and_member_forwarding" {
  command = plan
  variables {
    bucket     = "example-gallery"
    api_domain = "example.execute-api.ap-northeast-1.amazonaws.com"
  }
  assert {
    condition = (
      aws_cloudfront_cache_policy.public.min_ttl == 1 &&
      aws_cloudfront_cache_policy.public.default_ttl == 3600 &&
      aws_cloudfront_cache_policy.public.max_ttl == 3600 &&
      aws_cloudfront_cache_policy.static.min_ttl == 60 &&
      aws_cloudfront_cache_policy.static.default_ttl == 3600 &&
      aws_cloudfront_cache_policy.static.max_ttl == 3600 &&
      aws_cloudfront_distribution.site.default_cache_behavior[0].cache_policy_id == aws_cloudfront_cache_policy.static.id &&
      toset(aws_cloudfront_distribution.site.default_cache_behavior[0].allowed_methods) == toset(["GET", "HEAD"]) &&
      toset(aws_cloudfront_distribution.site.default_cache_behavior[0].cached_methods) == toset(["GET", "HEAD"])
    )
    error_message = "Preserve API and static TTLs, static methods, and static policy binding."
  }
  assert {
    condition = alltrue([for key in aws_cloudfront_cache_policy.public.parameters_in_cache_key_and_forwarded_to_origin :
      key.headers_config[0].header_behavior == "none" &&
      key.cookies_config[0].cookie_behavior == "none" &&
      key.query_strings_config[0].query_string_behavior == "none"
    ])
    error_message = "Public responses share a cache key across viewers."
  }
  assert {
    condition = (
      length(aws_cloudfront_distribution.site.ordered_cache_behavior) == 1 &&
      alltrue([for api in aws_cloudfront_distribution.site.ordered_cache_behavior :
        api.target_origin_id == "api" &&
        api.cache_policy_id == aws_cloudfront_cache_policy.public.id &&
        api.origin_request_policy_id == "b689b0a8-53d0-40ab-baf2-68738e2966ac" &&
        toset(api.cached_methods) == toset(["GET", "HEAD"])
      ])
    )
    error_message = "Forward Authorization via AllViewerExceptHostHeader and cache only GET/HEAD."
  }
}
