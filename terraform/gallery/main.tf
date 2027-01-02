variable "bucket" { type = string }
variable "api_domain" {
  type = string
  validation {
    condition     = can(regex("^[a-z0-9-]+[.]execute-api[.][a-z0-9-]+[.]amazonaws[.]com$", var.api_domain))
    error_message = "Specify the regional API Gateway hostname."
  }
}
variable "origin_ssl_protocols" {
  description = "Origin SSL/TLS protocols for the API origin. Override during import if the existing distribution allows older protocols."
  type        = set(string)
  default     = ["TLSv1.2"]
  nullable    = false
  validation {
    condition     = length(var.origin_ssl_protocols) > 0 && alltrue([for p in var.origin_ssl_protocols : contains(["SSLv3", "TLSv1", "TLSv1.1", "TLSv1.2"], p)])
    error_message = "Specify one or more valid CloudFront origin SSL protocols."
  }
}
variable "tags" {
  description = "Resource tags to preserve or apply on the CloudFront distribution."
  type        = map(string)
  default     = {}
  nullable    = false
}
data "aws_s3_bucket" "site" { bucket = var.bucket }

resource "aws_cloudfront_origin_access_control" "site" {
  name                              = var.bucket
  origin_access_control_origin_type = "s3"
  description                       = ""
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_cloudfront_cache_policy" "public" {
  name        = var.bucket
  min_ttl     = 1
  default_ttl = 3600
  max_ttl     = 3600
  parameters_in_cache_key_and_forwarded_to_origin {
    enable_accept_encoding_brotli = true
    enable_accept_encoding_gzip   = true
    cookies_config { cookie_behavior = "none" }
    headers_config { header_behavior = "none" }
    query_strings_config { query_string_behavior = "none" }
  }
}

resource "aws_cloudfront_cache_policy" "static" {
  name        = "gallery-${var.bucket}-static"
  min_ttl     = 60
  default_ttl = 3600
  max_ttl     = 3600
  parameters_in_cache_key_and_forwarded_to_origin {
    enable_accept_encoding_brotli = true
    enable_accept_encoding_gzip   = true
    cookies_config { cookie_behavior = "none" }
    headers_config { header_behavior = "none" }
    query_strings_config { query_string_behavior = "none" }
  }
}

resource "aws_cloudfront_distribution" "site" {
  enabled             = true
  default_root_object = "index.html"
  http_version        = "http1.1"
  tags                = var.tags
  lifecycle { prevent_destroy = true }

  origin {
    origin_id                = "site"
    domain_name              = data.aws_s3_bucket.site.bucket_regional_domain_name
    origin_access_control_id = aws_cloudfront_origin_access_control.site.id
  }
  origin {
    origin_id   = "api"
    domain_name = var.api_domain
    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = var.origin_ssl_protocols
    }
  }
  default_cache_behavior {
    target_origin_id       = "site"
    viewer_protocol_policy = "redirect-to-https"
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    cache_policy_id        = aws_cloudfront_cache_policy.static.id
    compress               = true
  }
  # AllViewerExceptHostHeader forwards Authorization. Public GET must ignore viewer identity.
  ordered_cache_behavior {
    path_pattern             = "/api/*"
    target_origin_id         = "api"
    viewer_protocol_policy   = "https-only"
    allowed_methods          = ["GET", "HEAD", "OPTIONS", "PUT", "PATCH", "POST", "DELETE"]
    cached_methods           = ["GET", "HEAD"]
    cache_policy_id          = aws_cloudfront_cache_policy.public.id
    origin_request_policy_id = "b689b0a8-53d0-40ab-baf2-68738e2966ac"
  }
  restrictions {
    geo_restriction { restriction_type = "none" }
  }
  viewer_certificate { cloudfront_default_certificate = true }
}

resource "aws_s3_bucket_policy" "read" {
  bucket = var.bucket
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "cloudfront.amazonaws.com" }
      Action    = "s3:GetObject"
      Resource  = "${data.aws_s3_bucket.site.arn}/*"
      Condition = { StringEquals = { "AWS:SourceArn" = aws_cloudfront_distribution.site.arn } }
    }]
  })
}
output "Domain" { value = aws_cloudfront_distribution.site.domain_name }
output "DistributionId" { value = aws_cloudfront_distribution.site.id }
