-- Each sync appends rows. Apply the cursor only to candidates, never to
-- the history used to determine whether a candidate has been superseded.
SELECT r.id, r.sync_id, r.account_id, NULL::text AS profile, r.region,
       r.resource_type, r.resource_id, ''::text AS arn, NULL::text AS name,
       '{}'::jsonb AS tags, r.resource_data, r.created_at, r.updated_at, r.last_refreshed
FROM aws_resources AS r
WHERE ($1::uuid IS NULL OR r.id > $1)
  AND r.resource_type IN ('RdsInstance','ElasticacheCluster','OpenSearchDomain',
                          'MskCluster','KinesisStream','SqsQueue','DynamoDbTable','S3Bucket')
  AND NOT EXISTS (
    SELECT 1 FROM aws_resources AS newer
    WHERE (newer.account_id, newer.region, newer.resource_type, newer.resource_id)
         = (r.account_id, r.region, r.resource_type, r.resource_id)
      AND (newer.last_refreshed, newer.id) > (r.last_refreshed, r.id)
  )
ORDER BY r.id
LIMIT $2;
