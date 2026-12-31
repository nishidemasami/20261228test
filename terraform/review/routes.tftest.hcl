mock_provider "aws" {
  mock_data "aws_ssm_parameter" {
    defaults = { insecure_value = "example.org" }
  }
}
run "review" {
  assert {
    condition     = aws_cloudfront_cache_policy.static.min_ttl == 60 && aws_cloudfront_cache_policy.static.max_ttl == 3600
    error_message = "Static assets require a 60 second minimum and a one hour maximum."
  }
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
    stage                = "release"
    service_name         = "example"
    secret_referer       = "test-only"
    origin_ssl_protocols = ["TLSv1", "TLSv1.1", "TLSv1.2"]
    tags = {
      Environment = "release"
    }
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
      one([for o in aws_cloudfront_distribution.review.origin : o.custom_origin_config[0].origin_ssl_protocols if o.origin_id == "ApiGatewayOrigin"]) == toset(["TLSv1", "TLSv1.1", "TLSv1.2"]),
      aws_cloudfront_distribution.review.tags["Environment"] == "release",
    ])
    error_message = "Preserve each imported SSM path, origin SSL protocols, and tags independently."
  }
}
