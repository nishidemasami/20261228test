mock_provider "aws" {}
run "gallery" {
  command = plan
  variables {
    bucket     = "example-gallery"
    api_domain = "example.execute-api.ap-northeast-1.amazonaws.com"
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
