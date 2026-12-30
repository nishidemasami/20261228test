mock_provider "aws" {
  mock_data "aws_ssm_parameter" {
    defaults = { insecure_value = "example.org" }
  }
}
run "review" {
  assert {
    condition     = data.aws_ssm_parameter.origin["api/ApiGatewayDomain"].name == "/develop/example/api/ApiGatewayDomain"
    error_message = "Use the stage and service name for omitted paths."
  }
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

run "release_with_existing_origins" {
  command = plan
  variables {
    stage          = "release"
    service_name   = "example"
    secret_referer = "test-only"
    ssm_paths = {
      ReviewWebsiteURL = "/develop/legacy/retained/ReviewWebsiteURL"
      ReviewBucketName = "/shared/site/name"
      ApiGatewayDomain = "/shared/api/domain"
    }
  }
  assert {
    condition = alltrue([
      data.aws_ssm_parameter.origin["retained/ReviewWebsiteURL"].name == "/develop/legacy/retained/ReviewWebsiteURL",
      data.aws_ssm_parameter.origin["retained/ReviewBucketName"].name == "/shared/site/name",
      data.aws_ssm_parameter.origin["api/ApiGatewayDomain"].name == "/shared/api/domain",
    ])
    error_message = "Preserve each imported SSM path independently."
  }
}
