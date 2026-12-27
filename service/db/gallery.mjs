import { DynamoDBClient } from "@aws-sdk/client-dynamodb";
import {
  DynamoDBDocumentClient,
  QueryCommand,
  PutCommand,
  GetCommand,
} from "@aws-sdk/lib-dynamodb";
const client = DynamoDBDocumentClient.from(new DynamoDBClient({}));
const TableName = process.env.TABLE;
export async function list(pk) {
  const { Items } = await client.send(
    new QueryCommand({
      TableName,
      KeyConditionExpression: "pk = :p",
      ExpressionAttributeValues: { ":p": pk },
      ProjectionExpression: "id, payload",
      ScanIndexForward: false,
      Limit: 30,
    }),
  );
  return Items.map(({ id, payload }) => ({ id, ...payload }));
}
export async function exists(id) {
  return !!(
    await client.send(
      new GetCommand({
        TableName,
        Key: { pk: "works", id },
        ProjectionExpression: "id",
        ConsistentRead: true,
      }),
    )
  ).Item;
}
export async function save(pk, id, author, payload) {
  await client.send(
    new PutCommand({ TableName, Item: { pk, id, author, payload } }),
  );
}
