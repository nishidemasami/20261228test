variable "service_name" { type = string }
variable "stage" {
  type = string
  validation {
    condition     = contains(["develop", "release"], var.stage)
    error_message = "Select develop or release."
  }
}
variable "function_name" { type = string }
variable "api_name" { type = string }
variable "lambda_zip" { type = string }
variable "architecture" {
  type    = string
  default = "arm64"
  validation {
    condition     = contains(["arm64", "x86_64"], var.architecture)
    error_message = "Use arm64 or x86_64."
  }
}
variable "cors_origin" {
  type = string
  validation {
    condition     = can(regex("^https://[A-Za-z0-9-]+([.][A-Za-z0-9-]+)*(:[0-9]{1,5})?$", var.cors_origin))
    error_message = "Specify one trusted HTTPS origin."
  }
}
variable "db_role_parameter" { type = string }
variable "dsql_endpoint_parameter" { type = string }
variable "tags" {
  description = "Common resource tags to preserve or apply across API resources."
  type        = map(string)
  default     = {}
  nullable    = false
}
variable "preserve_sam_tags" {
  description = "Set true when importing existing SAM-managed Lambda and HTTP API resources."
  type        = bool
  default     = false
  nullable    = false
}
data "aws_ssm_parameter" "role" { name = var.db_role_parameter }
data "aws_ssm_parameter" "endpoint" { name = var.dsql_endpoint_parameter }

resource "aws_lambda_function" "api" {
  function_name    = var.function_name
  filename         = var.lambda_zip
  source_code_hash = filebase64sha256(var.lambda_zip)
  role             = data.aws_ssm_parameter.role.insecure_value
  runtime          = "provided.al2023"
  handler          = "bootstrap"
  architectures    = [var.architecture]
  memory_size      = 128
  timeout          = 10
  tags             = merge(var.tags, var.preserve_sam_tags ? { "lambda:createdBy" = "SAM" } : {})
  environment {
    variables = { DSQL_ENDPOINT = data.aws_ssm_parameter.endpoint.insecure_value }
  }
  lifecycle { prevent_destroy = true }
}
resource "aws_apigatewayv2_api" "http" {
  name          = var.api_name
  protocol_type = "HTTP"
  tags          = merge(var.tags, var.preserve_sam_tags ? { "httpapi:createdBy" = "SAM" } : {})
  cors_configuration {
    allow_origins = [var.cors_origin]
    allow_headers = ["Content-Type"]
    allow_methods = ["POST", "GET", "OPTIONS"]
  }
  lifecycle { prevent_destroy = true }
}
resource "aws_apigatewayv2_integration" "lambda" {
  api_id                 = aws_apigatewayv2_api.http.id
  integration_type       = "AWS_PROXY"
  integration_uri        = aws_lambda_function.api.invoke_arn
  integration_method     = "POST"
  payload_format_version = "2.0"
}
resource "aws_lambda_permission" "gateway" {
  action        = "lambda:InvokeFunction"
  function_name = aws_lambda_function.api.function_name
  principal     = "apigateway.amazonaws.com"
  source_arn    = "${aws_apigatewayv2_api.http.execution_arn}/*/*/*"
}
resource "aws_apigatewayv2_route" "proxy" {
  api_id    = aws_apigatewayv2_api.http.id
  route_key = "ANY /{proxy+}"
  target    = "integrations/${aws_apigatewayv2_integration.lambda.id}"
}
resource "aws_apigatewayv2_stage" "default" {
  api_id      = aws_apigatewayv2_api.http.id
  name        = "$default"
  auto_deploy = true
  default_route_settings {
    throttling_rate_limit  = 10
    throttling_burst_limit = 100
  }
  tags = merge(var.tags, var.preserve_sam_tags ? { "httpapi:createdBy" = "SAM" } : {})
}
resource "aws_ssm_parameter" "domain" {
  name        = "/${var.stage}/${var.service_name}/api/ApiGatewayDomain"
  type        = "String"
  value       = trimprefix(aws_apigatewayv2_api.http.api_endpoint, "https://")
  description = "API GatewayのエンドポイントURL"
  tags        = var.tags
  depends_on  = [aws_apigatewayv2_stage.default, aws_apigatewayv2_route.proxy, aws_lambda_permission.gateway]
}
output "ApiGatewayDomain" { value = trimprefix(aws_apigatewayv2_api.http.api_endpoint, "https://") }
