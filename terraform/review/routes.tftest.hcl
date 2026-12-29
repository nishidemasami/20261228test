mock_provider "aws" {
  mock_data "aws_ssm_parameter" {
    defaults = { insecure_value = "example.org" }
  }
}
run "review" {
  command = plan
  variables {
    stage          = "develop"
    service_name   = "example"
    secret_referer = "test-only"
  }
  assert {
    condition     = aws_cloudfront_distribution.review.ordered_cache_behavior[0].cache_policy_id == "4135ea2d-6df8-44a3-9df3-4b5a84be39ad" && aws_cloudfront_distribution.review.default_cache_behavior[0].target_origin_id == "ReviewS3WebsiteOrigin"
    error_message = "Review API caching must stay disabled."
  }
}
