variable "service_name" { type = string }
variable "stage" {
  type = string
  validation {
    condition     = contains(["develop", "release"], var.stage)
    error_message = "Select develop or release."
  }
}
variable "secret_referer" {
  type      = string
  sensitive = true
  nullable  = false
  validation {
    condition     = length(trimspace(var.secret_referer)) > 0
    error_message = "A nonempty origin header is required."
  }
}
data "aws_ssm_parameter" "origin" {
  for_each = toset(["retained/ReviewWebsiteURL", "retained/ReviewBucketName", "api/ApiGatewayDomain"])
  name     = "/${var.stage}/${var.service_name}/${each.key}"
}
resource "aws_cloudfront_distribution" "review" {
  enabled             = true
  http_version        = "http2and3"
  price_class         = "PriceClass_200"
  default_root_object = "index.html"
  lifecycle { prevent_destroy = true }

  origin {
    origin_id   = "ReviewS3WebsiteOrigin"
    domain_name = data.aws_ssm_parameter.origin["retained/ReviewWebsiteURL"].insecure_value
    custom_header {
      name  = "Referer"
      value = var.secret_referer
    }
    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "http-only"
      origin_ssl_protocols   = ["TLSv1.2"]
    }
  }
  origin {
    origin_id   = "ApiGatewayOrigin"
    domain_name = data.aws_ssm_parameter.origin["api/ApiGatewayDomain"].insecure_value
    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = ["TLSv1.2"]
    }
  }
  default_cache_behavior {
    target_origin_id       = "ReviewS3WebsiteOrigin"
    viewer_protocol_policy = "redirect-to-https"
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    cache_policy_id        = "658327ea-f89d-4fab-a63d-7e88639e58f6"
    compress               = true
  }
  ordered_cache_behavior {
    path_pattern             = "/api/*"
    target_origin_id         = "ApiGatewayOrigin"
    viewer_protocol_policy   = "redirect-to-https"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "PATCH", "POST", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = "4135ea2d-6df8-44a3-9df3-4b5a84be39ad"
    origin_request_policy_id = "b689b0a8-53d0-40ab-baf2-68738e2966ac"
  }
  restrictions {
    geo_restriction { restriction_type = "none" }
  }
  viewer_certificate { cloudfront_default_certificate = true }
}
output "ServiceSubSystem" { value = "${var.service_name}-review" }
output "ReviewBucketName" { value = data.aws_ssm_parameter.origin["retained/ReviewBucketName"].insecure_value }
output "CloudFrontDomainName" { value = aws_cloudfront_distribution.review.domain_name }
output "ReviewCloudFrontDistributionId" { value = aws_cloudfront_distribution.review.id }
