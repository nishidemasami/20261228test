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
